# filemar

A fast, lightweight file manager for **Windows and Linux**, written in Rust with [GPUI](https://www.gpui.rs/), the UI
framework of the Zed editor.

Status: in development – tabs and tab groups, five views, dual pane, search and quick filters, preview and quick
look, embedded terminals, background file operations with undo, settings, self-update.
See [`PLAN.md`](PLAN.md) for scope, performance targets and phases.

## Building

Requirements: Rust (the version in `rust-toolchain.toml` is installed automatically by rustup).

- **Windows:** the MSVC build tools ("Desktop development with C++"). Build from PowerShell – in Git Bash,
  `/usr/bin/link` shadows the MSVC linker.
- **Linux:** a C toolchain plus the X11/Wayland development headers (e.g. on Debian/Ubuntu:
  `sudo apt install build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev`).

```sh
cargo build --release          # target/release/filemar(.exe)
cargo test                     # unit tests and the 600-line limit per code file
```

Release builds with a version bump into `publish/`:

```powershell
.\scripts\build.ps1            # Windows; -Patch for a patch bump, -NoBump to keep the version
```

```sh
./scripts/build.sh             # Linux; --patch, --no-bump
```

## Packaging and releases

```powershell
.\scripts\deploy.ps1 -Build -Notes "What is new"   # Windows: dist\filemar-<v>-windows-x86_64.zip + update manifest
```

```sh
./scripts/deploy.sh --build --notes "What is new"   # Linux: tarball, AppImage (with appimagetool), --deb
python3 scripts/publish.py --codeberg               # release v<version> on Codeberg (CODEBERG_TOKEN)
python3 scripts/publish.py --share /srv/filemar     # or a folder used as update source
```

The Windows ZIP, the Linux tarball and the AppImage update themselves from Codeberg releases (and from extra
sources set in Settings → Updates); a `.deb` is updated by the package manager. Details, the manifest format and
the full workflow: [`docs/releases.md`](docs/releases.md).

## Installing on Linux

Unpack a release (`filemar-<v>-linux-<arch>.zip` or `.tar.gz`) and run `./install.sh` (for the current user,
updates itself) or `sudo ./install.sh --system` (for all users, `/usr/local`). `./install.sh --uninstall` removes it.
Release ZIPs are built from a git commit or tag with `./scripts/release.sh [<tag>] [--tag]`.

## Rendering

GPUI draws on the GPU: Vulkan on Linux, DirectX 11 on Windows. Machines without a GPU (VMs, RDP sessions) use the
system's software adapter (WARP on Windows, llvmpipe on Linux). The first build fetches Zed's repository for GPUI
(pinned to one commit in `Cargo.toml`) and takes a few minutes.
