# Development

Building, testing and releasing filemar. The user-facing documentation is [`README.md`](../README.md); scope, phases
and performance targets are in [`PLAN.md`](../PLAN.md).

## Building

Requirements: Rust (the version in `rust-toolchain.toml` is installed automatically by rustup).

- **Windows:** the MSVC build tools ("Desktop development with C++"). Build from PowerShell – in Git Bash,
  `/usr/bin/link` shadows the MSVC linker.
- **Linux:** a C toolchain plus the X11/Wayland development headers (e.g. on Debian/Ubuntu:
  `sudo apt install build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev`).

```sh
cargo build --release          # target/release/filemar(.exe) and filemar-plugin-host(.exe)
cargo test                     # unit tests and the 600-line limit per code file
```

Release builds with a version bump into `publish/`:

```powershell
.\scripts\build.ps1            # Windows; -Patch for a patch bump, -NoBump to keep the version, -Install
```

```sh
./scripts/build.sh             # Linux; --patch, --no-bump, --install (install the build for the current user)
```

The first build fetches Zed's repository for GPUI (pinned to one commit in `Cargo.toml`) and takes a few minutes.

## Testing a checkout

After a `git pull` (or with `-Pull` / `--pull`), one script checks everything: formatting, clippy, all tests, a
build and the functional self-tests ([`bench-mode.md`](bench-mode.md)); a summary at the end, exit code 0 only when
all passed. Log and screenshots go to `target/selftest/<date-time>/`; `-HeapProfile` / `--heap-profile` adds a dhat
heap profile of the self-test and its largest allocation sites there.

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
the full workflow: [`releases.md`](releases.md). Release ZIPs are built from a git commit or tag with
`./scripts/release.sh [<tag>] [--tag]`.

From a checkout, `install.ps1` / `install.sh` take the program from `publish/` (after `build`) or `target/release/`.

Plugins: [`plugins.md`](plugins.md) (API, host, packaging with `scripts/plugins.py`).
