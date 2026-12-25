//! HTTPS without anything to configure: with auto HTTPS the server asks Stremio for the certificate
//! itself (no account needed), the web player can also ask through `/get-https` when somebody signs
//! in, and either way it is used as soon as it is on disk, without a restart.

use crate::routes::system::ServerSettings;
use axum::Router;
use axum_server::tls_rustls::RustlsConfig;
use base64::Engine;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const CHECK_EVERY: Duration = Duration::from_secs(3);
/// After a failed request, and how old a certificate gets before it is asked for again
/// (they last 90 days).
const RETRY_EVERY: Duration = Duration::from_secs(60);
const RENEW_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Marks a certificate as fetched by this server: one put there by hand is never replaced.
const FETCHED: &str = "https-cert.fetched";

/// Whether this process was started with `STREMIO_AUTO_HTTPS=1` or `--auto-https`.
pub fn asked_on_start() -> bool {
    std::env::var("STREMIO_AUTO_HTTPS").as_deref() == Ok("1") || std::env::args().any(|arg| arg == "--auto-https")
}

/// The name under which a network address is served with the wildcard certificate.
fn domain_for(ip_address: &str, common_name: &str) -> String {
    format!("{}.{}", ip_address.replace('.', "-"), common_name.trim_start_matches(['*', '.']))
}

/// The certificate and key in Stremio's answer: `result.certificate` is JSON text whose
/// `contents` holds both as base64 PEM.
fn read_answer(answer: &serde_json::Value) -> Result<(String, Vec<u8>, Vec<u8>), String> {
    let text = answer["result"]["certificate"]
        .as_str()
        .ok_or_else(|| format!("no certificate in the answer: {}", answer["error"]["message"]))?;
    let data: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("certificate JSON: {e}"))?;
    let pem = |name: &str| {
        let encoded = data["contents"][name].as_str().ok_or_else(|| format!("{name} is missing"))?;
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|e| format!("{name}: {e}"))
    };
    let common_name = data["commonName"].as_str().ok_or("commonName is missing")?;
    Ok((common_name.to_owned(), pem("Certificate")?, pem("PrivateKey")?))
}

/// Writes `https-cert.pem` and `https-key.pem` and returns the domain for `ip_address`.
pub async fn fetch_certificate(dir: &Path, ip_address: &str, auth_key: Option<&str>) -> Result<String, String> {
    let answer: serde_json::Value = reqwest::Client::new()
        .post("https://api.strem.io/api/certificateGet")
        .timeout(Duration::from_secs(20))
        .json(&serde_json::json!({ "authKey": auth_key, "ipAddress": ip_address }))
        .send()
        .await
        .map_err(|e| format!("API error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("JSON error: {e}"))?;
    let (common_name, cert, key) = read_answer(&answer)?;
    let domain = domain_for(ip_address, &common_name);
    for (name, content) in [("https-key.pem", &key), ("https-cert.pem", &cert), (FETCHED, &Vec::new())] {
        tokio::fs::write(dir.join(name), content).await.map_err(|e| format!("cannot write {name}: {e}"))?;
    }
    let url = format!("https://{domain}:{}", crate::DEFAULT_HTTPS_PORT);
    // Read by the installers, which show it at the end.
    if let Err(error) = tokio::fs::write(dir.join("https-address.txt"), &url).await {
        tracing::warn!(%error, "cannot write https-address.txt");
    }
    tracing::info!(%url, "Saved HTTPS certificate");
    Ok(domain)
}

fn needs_certificate(cert: &Path) -> bool {
    if !cert.exists() {
        return true;
    }
    std::fs::metadata(cert.with_file_name(FETCHED))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|age| age > RENEW_AFTER)
}

async fn keep_certificate(cert: PathBuf, ip_address: String) {
    let Some(dir) = cert.parent().map(Path::to_path_buf) else { return };
    loop {
        if needs_certificate(&cert)
            && let Err(error) = fetch_certificate(&dir, &ip_address, None).await
        {
            tracing::warn!(%error, "HTTPS certificate request failed, trying again later");
        }
        tokio::time::sleep(RETRY_EVERY).await;
    }
}

/// The address other devices of the network reach this computer at. Nothing is sent: connecting
/// a UDP socket only makes the system choose the interface.
fn lan_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

fn is_local(address: &str) -> bool {
    if_addrs::get_if_addrs()
        .map(|all| all.iter().any(|i| i.ip().to_string() == address))
        .unwrap_or(true)
}

/// With `ServerConfig::auto_https`, `remoteHttps` follows this computer's
/// address: it is filled in when empty and corrected when the address no longer exists here.
pub fn choose_address(settings: &mut ServerSettings) {
    let current = settings.remote_https.as_deref().unwrap_or("");
    if !current.is_empty() && is_local(current) {
        return;
    }
    if let Some(ip) = lan_address() {
        tracing::info!(%ip, "HTTPS address chosen for this computer");
        settings.remote_https = Some(ip.to_string());
    }
}

fn modified(cert: &Path, key: &Path) -> Option<(SystemTime, SystemTime)> {
    let time = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    Some((time(cert)?, time(key)?))
}

/// Waits for a certificate, serves HTTPS with it, and loads each new one that replaces it.
/// With `auto_ip` the certificate for that address is also fetched and renewed here.
pub async fn serve(addr: SocketAddr, cert: PathBuf, key: PathBuf, auto_ip: Option<String>, app: Router) {
    if let Some(ip) = auto_ip.filter(|ip| !ip.is_empty()) {
        tokio::spawn(keep_certificate(cert.clone(), ip));
    }
    let mut announced = false;
    let (config, mut loaded) = loop {
        if let Some(found) = modified(&cert, &key) {
            match RustlsConfig::from_pem_file(&cert, &key).await {
                Ok(config) => break (config, found),
                Err(error) => tracing::warn!(%error, "HTTPS certificate not usable yet"),
            }
        } else if !announced {
            announced = true;
            tracing::info!("No HTTPS certificate yet");
        }
        tokio::time::sleep(CHECK_EVERY).await;
    };
    tracing::info!("Starting HTTPS server on {addr}");
    let reload = config.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(CHECK_EVERY).await;
            let Some(found) = modified(&cert, &key).filter(|found| *found != loaded) else { continue };
            match reload.reload_from_pem_file(&cert, &key).await {
                Ok(()) => {
                    loaded = found;
                    tracing::info!("HTTPS certificate renewed");
                }
                // The two files are written one after the other: tried again at the next check.
                Err(error) => tracing::warn!(%error, "new HTTPS certificate not usable yet"),
            }
        }
    });
    if let Err(error) = axum_server::bind_rustls(addr, config)
        .serve(app.into_make_service_with_connect_info::<SocketAddr>())
        .await
    {
        tracing::error!(%error, "HTTPS server error");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_certificate_answer_and_names_the_address() {
        let inner = r#"{"commonName":"*.abc.stremio.rocks","contents":{"Certificate":"Y2VydA==","PrivateKey":"a2V5"}}"#;
        let answer = serde_json::json!({ "result": { "certificate": inner } });
        let (name, cert, key) = read_answer(&answer).unwrap();
        assert_eq!((cert, key), (b"cert".to_vec(), b"key".to_vec()));
        assert_eq!(domain_for("192.168.1.20", &name), "192-168-1-20.abc.stremio.rocks");
    }
}
