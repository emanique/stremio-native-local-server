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
    assert_eq!(app.default_cache_size, 8_589_934_592.0);
    let central = stream_server::ServerConfig::binary_default();
    assert_eq!(central.https_addr.unwrap().port(), stream_server::DEFAULT_HTTPS_PORT);
    assert_eq!(central.default_cache_size, 53_687_091_200.0);
    assert!(!central.auto_https, "only with --auto-https");
}

/// The cache size a server starts with, on top of what is already in its folders.
fn cache_size_at_start(root: &std::path::Path) -> anyhow::Result<f64> {
    let handle = stream_server::start(stream_server::ServerConfig {
        http_addr: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
        config_dir: Some(root.join("config")),
        cache_dir: Some(root.join("cache")),
        ..stream_server::ServerConfig::embedded()
    })?;
    let settings: serde_json::Value =
        reqwest::blocking::get(format!("http://{}/settings", handle.http_addr()))?.json()?;
    handle.shutdown()?;
    handle.join()?;
    Ok(settings["values"]["cacheSize"].as_f64().unwrap())
}

#[test]
fn the_smaller_cache_is_only_for_new_installations() -> anyhow::Result<()> {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let film = |root: &std::path::Path| -> anyhow::Result<()> {
        std::fs::create_dir_all(root.join("cache/torrent-cache/film"))?;
        Ok(std::fs::write(root.join("cache/torrent-cache/film/film.mkv"), b"film")?)
    };

    let new = tempfile::tempdir()?;
    assert_eq!(cache_size_at_start(new.path())?, 8.0 * GIB);
    film(new.path())?;
    assert_eq!(cache_size_at_start(new.path())?, 8.0 * GIB, "the same after a restart");

    let old = tempfile::tempdir()?;
    film(old.path())?;
    assert_eq!(cache_size_at_start(old.path())?, 10.0 * GIB, "used before, never saved");

    let path = new.path().join("config/settings.json");
    let mut saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    saved["cacheSize"] = (50.0 * GIB).into();
    std::fs::write(&path, saved.to_string())?;
    assert_eq!(cache_size_at_start(new.path())?, 50.0 * GIB, "chosen by the person");
    Ok(())
}

/// An app that goes from a central server to its own must not bring the central's settings along,
/// whichever way it sends them: a smaller limit would delete the films kept on the device.
#[test]
fn the_server_of_an_app_refuses_the_settings_of_a_central_server() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let handle = stream_server::start(stream_server::ServerConfig {
        http_addr: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
        config_dir: Some(root.path().join("config")),
        cache_dir: Some(root.path().join("cache")),
        ..stream_server::ServerConfig::embedded()
    })?;
    let url = format!("http://{}/settings", handle.http_addr());
    let client = reqwest::blocking::Client::new();
    let read = || -> anyhow::Result<serde_json::Value> { Ok(client.get(&url).send()?.json::<serde_json::Value>()?["values"].clone()) };
    let post = |body: &serde_json::Value| -> anyhow::Result<bool> {
        let answer: serde_json::Value = client.post(&url).json(body).send()?.json()?;
        Ok(answer["success"] == true)
    };
    let own = read()?;

    let mut central = own.clone();
    central["cacheSize"] = 1.into();
    central["btMaxConnections"] = 7.into();
    central["btDownloadSpeedSoftLimit"] = 1_048_576.into();
    central["cacheRoot"] = "/var/lib/stremio-central-server/cache/stremio-server".into();
    assert!(!post(&central)?, "with the central's folder");
    central["cacheRoot"] = serde_json::Value::Null;
    assert!(!post(&central)?, "with an empty folder");
    central.as_object_mut().unwrap().remove("cacheRoot");
    assert!(!post(&central)?, "without the folder");
    assert_eq!(read()?, own, "nothing changed");

    assert!(post(&serde_json::json!({ "cacheSize": 5_368_709_120_u64 }))?, "one setting, by the person");
    let mut same = read()?;
    same["btMaxConnections"] = 60.into();
    assert!(post(&same)?, "its own settings, by the person");
    let now = read()?;
    assert_eq!((now["cacheSize"].as_f64(), now["btMaxConnections"].as_u64()), (Some(5_368_709_120.0), Some(60)));

    handle.shutdown()?;
    handle.join()?;
    Ok(())
}

#[test]
fn an_updated_server_shows_its_own_version() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    cache_size_at_start(root.path())?;
    let path = root.path().join("config/settings.json");
    let mut saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    saved["serverVersion"] = "0.1.8".into();
    std::fs::write(&path, saved.to_string())?;

    let handle = stream_server::start(stream_server::ServerConfig {
        http_addr: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
        config_dir: Some(root.path().join("config")),
        cache_dir: Some(root.path().join("cache")),
        ..stream_server::ServerConfig::embedded()
    })?;
    let settings: serde_json::Value =
        reqwest::blocking::get(format!("http://{}/settings", handle.http_addr()))?.json()?;
    assert_eq!(settings["values"]["serverVersion"], stream_server::VERSION);
    let dashboard: serde_json::Value =
        reqwest::blocking::get(format!("http://{}/dashboard.json", handle.http_addr()))?.json()?;
    assert!(dashboard.to_string().contains(&format!("\"version\":\"{}\"", stream_server::VERSION)));
    handle.shutdown()?;
    handle.join()?;
    Ok(())
}

/// The path of an updater beside the program must not be enough: an app never updates this way.
#[test]
fn an_app_is_not_updated_from_the_server() -> anyhow::Result<()> {
    let updater = std::env::current_exe()?.with_file_name(if cfg!(windows) { "update.ps1" } else { "update.sh" });
    std::fs::write(&updater, "")?;
    let root = tempfile::tempdir()?;
    let start = |package_updates| {
        stream_server::start(stream_server::ServerConfig {
            http_addr: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
            config_dir: Some(root.path().join("config")),
            cache_dir: Some(root.path().join("cache")),
            package_updates,
            ..stream_server::ServerConfig::embedded()
        })
    };
    let client = reqwest::blocking::Client::new();
    let request = root.path().join("config/update-request");
    let turn_on = |base: &str| -> anyhow::Result<bool> {
        client.post(format!("{base}/settings")).json(&serde_json::json!({ "autoUpdateEnabled": true })).send()?;
        let settings: serde_json::Value = client.get(format!("{base}/settings")).send()?.json()?;
        Ok(settings["values"]["autoUpdateEnabled"] == true)
    };

    assert!(!stream_server::ServerConfig::embedded().package_updates);
    let app = start(false)?;
    let base = format!("http://{}", app.http_addr());
    let answer: serde_json::Value = client.get(format!("{base}/package-update")).send()?.json()?;
    assert_eq!(answer["supported"], false);
    assert_eq!(answer["current"], stream_server::VERSION);
    assert_eq!(client.post(format!("{base}/package-update")).send()?.status(), 404);
    assert!(!request.exists());
    assert!(!turn_on(&base)?);
    app.shutdown()?;
    app.join()?;

    let central = start(true)?;
    let base = format!("http://{}", central.http_addr());
    assert!(turn_on(&base)?);
    assert_eq!(client.post(format!("{base}/package-update")).send()?.status(), 202);
    assert!(request.exists());
    central.shutdown()?;
    central.join()?;
    std::fs::remove_file(updater)?;
    Ok(())
}
