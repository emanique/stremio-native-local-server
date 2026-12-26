<p align="center">
  <img src=".github/readme/banner.png" alt="Stremio Native Local Server" width="100%">
</p>

<p align="center">
  <a href="https://github.com/emanique/stremio-native-local-server/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/emanique/stremio-native-local-server?style=for-the-badge&label=version&color=c2410c"></a>
  <img alt="Rust libtorrent" src="https://img.shields.io/badge/Rust-libtorrent-334155?style=for-the-badge&logo=rust&logoColor=white">
  <img alt="Runs on Windows · Linux · Android" src="https://img.shields.io/badge/Runs_on-Windows_%C2%B7_Linux_%C2%B7_Android-334155?style=for-the-badge">
  <img alt="Licence MIT" src="https://img.shields.io/badge/Licence-MIT-334155?style=for-the-badge">
</p>

<p align="center">
  <a href="https://github.com/emanique/stremio-native-central-server">🟣 Central Server</a> ·
  <a href="https://github.com/emanique/stremio-native-app-windows">🔵 Windows App</a> ·
  <a href="https://github.com/emanique/stremio-native-app-android">🟢 Android App</a> ·
  <a href="https://github.com/emanique/stremio-native-app-androidtv">🩷 Android TV App</a> ·
  <b>🟠 Local Server</b>
</p>

**The streaming engine shared by Stremio Native.** It runs inside the Windows, Android and Android TV apps, and it is also the base of the central server. A fix is made once, here, and each project moves to it when it changes the version it is pinned to.

> **🇵🇹 Português:** o motor de streaming comum a todo o Stremio Native: corre dentro das apps Windows, Android e Android TV e é a base do servidor central. Quem só quer ver filmes não precisa de instalar nada daqui; basta uma das apps ou o servidor central.

## ✨ Features

| | |
| --- | --- |
| 🧲 **Torrents** | Plays while it downloads, on top of libtorrent |
| 🔄 **HLS conversion** | With FFmpeg, on the graphics card or the processor |
| 🗜️ **Archives** | Plays videos inside ZIP, 7z, TAR and NZB, and RAR where it is turned on |
| 🎞️ **MyPlaylist** | An add-on with the films kept in the cache |
| 📊 **Cache and dashboard** | What Server Config shows and changes in every app |
| 💬 **Portuguese subtitles** | Generated or live, when the central server's scripts are installed |
| 🛡️ **Protected settings** | Refuses to save settings that belong to another server |

## 🧩 The Stremio Native ecosystem

Five repositories, one system. Each app works alone with the server it has inside, or together with the central server of the house. The highlighted box is this repository.

```mermaid
flowchart TB
    subgraph screens["📺 Where you watch"]
        direction LR
        win["🔵 Windows App"]
        phone["🟢 Android App"]
        tv["🩷 Android TV App"]
        web["🌐 Any browser"]
    end
    central["🟣 Central Server<br/>films, web player, subtitles, conversion"]
    local["🟠 Local Server<br/>shared streaming engine"]

    win & phone & tv -->|"home network"| central
    web -->|"web player"| central
    local -.->|"built into"| win & phone & tv
    local -.->|"base of"| central

    style central fill:#7c3aed,color:#ffffff,stroke:#7c3aed,stroke-width:1px
    style win fill:#1d4ed8,color:#ffffff,stroke:#1d4ed8,stroke-width:1px
    style phone fill:#15803d,color:#ffffff,stroke:#15803d,stroke-width:1px
    style tv fill:#be185d,color:#ffffff,stroke:#be185d,stroke-width:1px
    style local fill:#c2410c,color:#ffffff,stroke:#facc15,stroke-width:5px
    style web fill:#475569,color:#ffffff,stroke:#475569
```

Solid lines are used while you watch; dotted lines are code shared when each project is built.

| Repository | What it does |
| --- | --- |
| 🟣 [Central Server](https://github.com/emanique/stremio-native-central-server) | Keeps the films on one computer and serves them to the whole house, with a web player for any browser |
| 🔵 [Windows App](https://github.com/emanique/stremio-native-app-windows) | Desktop app for Windows 10 and 11 |
| 🟢 [Android App](https://github.com/emanique/stremio-native-app-android) | App for phones and tablets |
| 🩷 [Android TV App](https://github.com/emanique/stremio-native-app-androidtv) | App for TVs and TV boxes, used with the remote control |
| 🟠 **Local Server** (this one) | The streaming engine: inside the three apps, and the base of the central server |

### What each screen can do

| | 🔵 Windows | 🟢 Android | 🩷 Android TV | 🌐 Web player |
| --- | :---: | :---: | :---: | :---: |
| Works without a central server | ✅ | ✅ | ✅ | |
| Finds the central server on the network | ✅ | ✅ | ✅ | comes from it |
| MyPlaylist: the films the server keeps, in every account | ✅ | ✅ | ✅ | ✅ |
| Continue Watching uses the source the server already has | ✅ | ✅ | ✅ | ✅ |
| Server Config: dashboard, cache and settings | ✅ | ✅ | ✅ | ✅ |
| Live Portuguese subtitles, made by the central server | ✅ | ✅ | ✅ | ✅ |
| Video converted by the central server when needed | ✅ | ✅ | ✅ | ✅ |
| Updates | by itself | by itself | by itself | with the server |

## 🔗 How each project uses it

| Project | How | Features |
| --- | --- | --- |
| 🔵 [Windows App](https://github.com/emanique/stremio-native-app-windows) | Cargo git dependency on the package `server`, pinned with `rev` | `libtorrent` |
| 🟢 [Android](https://github.com/emanique/stremio-native-app-android) and 🩷 [Android TV](https://github.com/emanique/stremio-native-app-androidtv) | `libstream_server-<abi>.so` from a release, checked with its SHA-256 | `libtorrent,rar` |
| 🟣 [Central Server](https://github.com/emanique/stremio-native-central-server) | Copy of this code in `server/` | default (`libtorrent,rar`) |

> [!IMPORTANT]
> Published commits and tags are never rewritten, because the projects are pinned to them.

- `rar` can be turned off: the UnRAR licence does not go with the GPL of the Windows app.
- `STREAM_SERVER_SKIP_WINDOWS_RESOURCES=1` leaves out the icon and manifest, for an app that has its own.

## 🎛️ Inside an app or as the central server

| | Inside an app | Central server |
| --- | --- | --- |
| Configuration | `ServerConfig::embedded()` | `ServerConfig::binary_default()`, used by the `server` program |
| Who reaches it | Only this device (`127.0.0.1:11470`) | The whole network, on 11470 and on 12470 for HTTPS |
| Certificate | None | `--auto-https` (or `STREMIO_AUTO_HTTPS=1`) fetches and renews it |
| Film left halfway | Stops downloading | Goes on at 1 MB/s |
| Cache of a new installation | Up to 8 GB | Up to 50 GB |
| Updates | With the app | From Server Config (`/package-update`), when its package left an updater beside the program |

The first cache size is never more than half of the free disk, and a saved one never changes. In an app, whatever goes further is turned on by the app, when the person chooses it. `--data-dir FOLDER` keeps settings and cache together in one folder.

The installers, web player and subtitle scripts are in the central server's repository.

## 🛠️ Build and test

### 🐧 Linux (Ubuntu 22.04 or later)

```bash
sudo apt-get install build-essential cmake pkg-config libssl-dev libboost-dev libclang-dev \
  libgtk-3-dev libayatana-appindicator3-dev libxdo-dev
bash scripts/install-libtorrent.sh      # libtorrent 2.1.1 with our correction, in /usr/local
cargo test --locked -p server -p enginefs
cargo build --release --locked -p server --bin server
```

### 🪟 Windows

libtorrent comes from vcpkg, with `--triplet=x64-windows-static-md-release`, `--overlay-triplets=triplets` and `--overlay-ports=vcpkg-overlays`.

### 🤖 Android

`scripts/build-android.sh arm64-v8a` (or `armeabi-v7a`, `x86`, `x86_64`) leaves `dist/libstream_server-<abi>.so`. What it needs is at the top of the script.

> [!NOTE]
> `vcpkg-overlays/libtorrent/part-file-incomplete-last-piece.patch` corrects a libtorrent defect that stopped a second episode of the same torrent from opening. Every build of libtorrent needs it.

### Publish a version

The version in `server/Cargo.toml` is the one shown in the apps, and has to be the same as the tag. The central server sets `STREMIO_SERVER_VERSION` when it builds, to show the version of its own package.

A tag `vX.Y.Z` builds the four Android libraries once and publishes them with `SHA256SUMS`. Nothing is built on an ordinary push: the tests are run before, with the commands above.

## 📄 Licence

[MIT](LICENSE). A changed version of [stream-server](https://github.com/perpetus/stream-server) (MIT). `bindings/async-rar` includes UnRAR, which has its own licence.

---

<p align="center"><sub>Community project, not affiliated with or endorsed by Stremio.</sub></p>
