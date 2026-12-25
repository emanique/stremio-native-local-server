#[test]
fn starts_and_stops_embedded_server() -> anyhow::Result<()> {
    let config_dir = tempfile::tempdir()?;
    let cache_dir = tempfile::tempdir()?;

    let handle = stream_server::start(stream_server::ServerConfig {
        // Tests must not compete with a running desktop instance (or another
        // test process) for the production port.
        http_addr: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
        config_dir: Some(config_dir.path().join("config")),
        cache_dir: Some(cache_dir.path().join("cache")),
        ..stream_server::ServerConfig::default()
    })?;

    let response = reqwest::blocking::get(format!("http://{}/heartbeat", handle.http_addr()))?
        .error_for_status()?;
    let body: serde_json::Value = response.json()?;
    assert_eq!(body["success"], true);

    // Inside an app nothing goes on downloading and no certificate is fetched unless the person
    // asks for it: that is only how the central server starts.
    let settings: serde_json::Value =
        reqwest::blocking::get(format!("http://{}/settings", handle.http_addr()))?.json()?;
    assert_eq!(settings["values"]["btDownloadSpeedSoftLimit"], 0.0);
    assert!(settings["values"]["remoteHttps"].is_null());
    assert!(!config_dir.path().join("config").join("https-cert.pem").exists());

    handle.shutdown()?;
    assert_eq!(
        handle.join()?,
        Some(stream_server::ShutdownSource::External)
    );

    Ok(())
}

#[test]
fn only_the_central_server_has_an_https_port() {
    let app = stream_server::ServerConfig::embedded();
    assert_eq!((app.https_addr, app.auto_https), (None, false));
    let central = stream_server::ServerConfig::binary_default();
    assert_eq!(central.https_addr.unwrap().port(), stream_server::DEFAULT_HTTPS_PORT);
    assert!(!central.auto_https, "only with --auto-https");
}
