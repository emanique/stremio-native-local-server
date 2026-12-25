//! Updates of an installed central server, from the releases of its own repository only.
//!
//! The server has few rights and no password, so it does not install anything: it leaves a request
//! file, and an updater that runs with the rights of the system picks the latest release by itself.
//! Only a packaged installation has that updater next to the program; elsewhere, and always inside an
//! app, this is switched off.

use crate::state::AppState;
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LATEST: &str = "https://github.com/emanique/stremio-native-central-server/releases/latest";
const ASK_AGAIN_AFTER: Duration = Duration::from_secs(15 * 60);
static SEEN: Mutex<Option<(Instant, String)>> = Mutex::new(None);

pub fn router() -> Router<AppState> {
    Router::new().route("/package-update", get(status).post(install))
}

/// Where the updater of the installation writes what it is doing, when there is one.
fn updater_status_file(state: &AppState) -> Option<PathBuf> {
    if !state.package_updates {
        return None;
    }
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    if cfg!(windows) {
        dir.join("update.ps1").is_file().then(|| dir.join("update-status.txt"))
    } else {
        dir.join("update.sh").is_file().then(|| PathBuf::from("/run/stremio-central-update/status"))
    }
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

fn is_newer(latest: &str, current: &str) -> bool {
    matches!((numbers(latest), numbers(current)), (Some(l), Some(c)) if l > c)
}

/// A page of another site must not start an update through the browser of someone in this network.
fn is_from_this_server(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    match text(header::ORIGIN) {
        None => true,
        Some(origin) => origin.split_once("://").map(|(_, host)| host) == text(header::HOST),
    }
}

async fn latest_version() -> Option<String> {
    if let Some((at, version)) = SEEN.lock().ok()?.clone()
        && at.elapsed() < ASK_AGAIN_AFTER
    {
        return Some(version);
    }
    // GitHub answers with a redirection to the page of the tag.
    let response = reqwest::Client::new()
        .head(LATEST)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    let version = response.url().path().rsplit_once("/tag/v")?.1.to_string();
    numbers(&version)?;
    *SEEN.lock().ok()? = Some((Instant::now(), version.clone()));
    Some(version)
}

/// Whether this installation has an updater next to the program.
pub fn is_packaged(state: &AppState) -> bool {
    updater_status_file(state).is_some()
}

/// The updater is at work. A status left behind by a restart of the machine stops counting.
fn is_busy(status: &std::path::Path) -> bool {
    let recent = std::fs::metadata(status)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(8 * 3600)));
    recent
        && std::fs::read_to_string(status)
            .is_ok_and(|s| matches!(s.trim(), "waiting" | "installing"))
}

/// With automatic updates switched on, asks for each new version. The updater then waits until
/// nobody has watched for a while, and installs it the same way as the button does.
pub async fn run_automatic(state: AppState) {
    let mut looked: Option<Instant> = None;
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let (on, hours) = {
            let s = state.settings.read().await;
            (s.auto_update_enabled, s.update_check_interval_hours.max(1))
        };
        if !on {
            looked = None;
            continue;
        }
        let every = Duration::from_secs(hours.saturating_mul(3600));
        if looked.is_some_and(|at| at.elapsed() < every) {
            continue;
        }
        let Some(status) = updater_status_file(&state) else {
            continue;
        };
        let request = state.config_dir.join("update-request");
        if request.exists() || is_busy(&status) {
            continue;
        }
        looked = Some(Instant::now());
        if latest_version()
            .await
            .is_some_and(|l| is_newer(&l, crate::VERSION))
            && let Err(err) = std::fs::write(request, b"auto\n")
        {
            tracing::warn!(error = %err, "the automatic update could not be requested");
        }
    }
}

async fn status(State(state): State<AppState>) -> impl IntoResponse {
    let Some(file) = updater_status_file(&state) else {
        return Json(json!({ "supported": false, "current": crate::VERSION }));
    };
    let latest = latest_version().await;
    // The new server may answer while the updater is still finishing.
    let done = latest.as_deref().is_some_and(|l| !is_newer(l, crate::VERSION));
    let running = if state.config_dir.join("update-request").exists() {
        Some("requested".to_string())
    } else {
        std::fs::read_to_string(file).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
            .filter(|s| !(done && matches!(s.as_str(), "waiting" | "installing")))
    };
    Json(json!({
        "supported": true,
        "current": crate::VERSION,
        "latest": latest,
        "available": latest.as_deref().is_some_and(|l| is_newer(l, crate::VERSION)),
        "state": running,
    }))
}

async fn install(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if updater_status_file(&state).is_none() {
        return (StatusCode::NOT_FOUND, "this installation is not updated from here");
    }
    if !is_from_this_server(&headers) {
        return (StatusCode::FORBIDDEN, "open the web player of this server to update it");
    }
    match std::fs::write(state.config_dir.join("update-request"), b"update\n") {
        Ok(()) => (StatusCode::ACCEPTED, "update requested"),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "the request could not be saved"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_is_offered() {
        assert!(is_newer("1.0.10", "1.0.9"));
        assert!(!is_newer("1.0.6", "1.0.6"));
        assert!(!is_newer("1.0.5", "1.0.6"));
        assert!(!is_newer("1.0.6-evil", "1.0.5"));
    }

    #[test]
    fn another_site_cannot_ask_for_an_update() {
        let headers = |origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, "192.0.2.5:11470".parse().unwrap());
            if let Some(o) = origin {
                h.insert(header::ORIGIN, o.parse().unwrap());
            }
            h
        };
        assert!(is_from_this_server(&headers(None)));
        assert!(is_from_this_server(&headers(Some("http://192.0.2.5:11470"))));
        assert!(!is_from_this_server(&headers(Some("https://example.com"))));
        assert!(!is_from_this_server(&headers(Some("null"))));
    }
}
