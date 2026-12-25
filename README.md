# stremio-native-local-server

The streaming server shared by Stremio Native: it runs inside the Windows, Android phone and
Android TV apps, and it is also the base of the
[central server](https://github.com/emanique/stremio-native-central-server). A fix is made once,
here, and each project moves to it when it changes the version it is pinned to.

It is a changed version of [stream-server](https://github.com/perpetus/stream-server) (MIT), written
in Rust on top of libtorrent.

## How each project uses it

| Project | How | Features |
|---|---|---|
| Windows app | Cargo git dependency on the package `server`, pinned with `rev` | `libtorrent` |
| Android phone and TV apps | `libstream_server-<abi>.so` from a release, checked with its SHA-256 | `libtorrent,rar` |
| Central server | git submodule in `server/`, pinned to a tag | default (`libtorrent,rar`) |

Published commits and tags are never rewritten, because the projects are pinned to them.

- `rar` can be turned off: the UnRAR licence does not go with the GPL of the Windows app.
- `STREAM_SERVER_SKIP_WINDOWS_RESOURCES=1` leaves out the icon and manifest, for an app that has
  its own.

## Inside an app or as the central server

The apps start it with `ServerConfig::embedded()`: it answers only on this device
(`127.0.0.1:11470`), has no HTTPS port, asks for no certificate, stops downloading when a film
is left, and a new installation keeps up to 8 GB of cache. Whatever goes further has to be turned on by the app, when the person chooses it.

What only the central server does is in `ServerConfig::binary_default()`, used by the `server`
program:

- it listens on the whole network, and on port 12470 for HTTPS;
- `--auto-https` (or `STREMIO_AUTO_HTTPS=1`) fetches and renews the certificate by itself;
- when its package left an updater beside the program, Server Config can update it, by hand or
  automatically (`/package-update`);
- `--data-dir FOLDER` keeps settings and cache together in one folder;
- new installations go on downloading at 1 MB/s what was left halfway, and keep up to 50 GB of
  cache.

The cache size of a new installation is never more than half of the free disk, and a saved one never
changes.

Its installers, web player and subtitle scripts are in the central server's repository.

## Build and test

Linux (Ubuntu 22.04 or later):

```sh
sudo apt-get install build-essential cmake pkg-config libssl-dev libboost-dev libclang-dev \
  libgtk-3-dev libayatana-appindicator3-dev libxdo-dev
bash scripts/install-libtorrent.sh      # libtorrent 2.1.1 with our correction, in /usr/local
cargo test --locked -p server -p enginefs
cargo build --release --locked -p server --bin server
```

Windows: libtorrent comes from vcpkg, with `--triplet=x64-windows-static-md-release`,
`--overlay-triplets=triplets` and `--overlay-ports=vcpkg-overlays`.

Android: `scripts/build-android.sh arm64-v8a` (or `armeabi-v7a`, `x86`, `x86_64`), which leaves
`dist/libstream_server-<abi>.so`. What it needs is at the top of the script.

## Releases

The version in `server/Cargo.toml` is the one shown in the apps, and has to be the same as the tag. The
central server sets `STREMIO_SERVER_VERSION` when it builds, to show the version of its own package.

A tag `vX.Y.Z` builds the four Android libraries once and publishes them with `SHA256SUMS`. Nothing
is built on an ordinary push: the tests are run before, with the commands above.

`vcpkg-overlays/libtorrent/part-file-incomplete-last-piece.patch` corrects a libtorrent defect that
stopped a second episode of the same torrent from opening. Every build of libtorrent needs it.

## Licence

[MIT](LICENSE). `bindings/async-rar` includes UnRAR, which has its own licence.
