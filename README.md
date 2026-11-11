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
.\scripts\build.ps1            # Windows; -Patch for a patch bump, -NoBump to keep the version, -Install
```

```sh
./scripts/build.sh             # Linux; --patch, --no-bump, --install (install the build for the current user)
```

## Testing a checkout

After a `git pull` (or with `-Pull` / `--pull`), one script checks everything: formatting, clippy, all tests, a
build and the functional self-tests ([`docs/bench-mode.md`](docs/bench-mode.md)); a summary at the end, exit code 0
only when all passed. Log and screenshots go to `target/selftest/<date-time>/`; `-HeapProfile` / `--heap-profile`
adds a dhat heap profile of the self-test and its largest allocation sites there.

```powershell
.\scripts\test.ps1 [-Pull] [-Release] [-Quick] [-NoTests] [-NoSelfTest] [-Groups plugins,zip] [-HeapProfile] [-Cross]
```

```sh
./scripts/test.sh [--pull] [--release] [--quick] [--no-tests] [--no-selftest] [--groups plugins,zip] [--heap-profile] [--cross]
```

On Windows the self-test opens a filemar window (with a configuration of its own) and closes it at the end; on
Linux it runs in a headless sway (`scripts/headless.sh`, needs `sway`), never on the desktop.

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

## Installing

**Windows:** unpack the release ZIP and run `.\install.ps1` in PowerShell (for the current user,
`%LOCALAPPDATA%\Programs\filemar`, updates itself; Start menu entry, PATH, "Installed apps" entry; `-Desktop` adds a
desktop shortcut) or `.\install.ps1 -System` from an administrator PowerShell (all users, `%ProgramFiles%\filemar`).
`.\install.ps1 -Uninstall` (or "Installed apps") removes it. A blocked script runs with
`powershell -ExecutionPolicy Bypass -File .\install.ps1`.

**Linux:** unpack a release (`filemar-<v>-linux-<arch>.zip` or `.tar.gz`) and run `./install.sh` (for the current
user, updates itself) or `sudo ./install.sh --system` (for all users, `/usr/local`). `./install.sh --uninstall`
removes it.

From a checkout, both take the program from `publish/` (after `build`) or `target/release/`.
Release ZIPs are built from a git commit or tag with `./scripts/release.sh [<tag>] [--tag]`.

## Rendering

GPUI draws on the GPU: Vulkan on Linux, DirectX 11 on Windows. Machines without a GPU (VMs, RDP sessions) use the
system's software adapter (WARP on Windows, llvmpipe on Linux). The first build fetches Zed's repository for GPUI
(pinned to one commit in `Cargo.toml`) and takes a few minutes.
