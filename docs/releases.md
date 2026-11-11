# Releases and updates

filemar is released as packages per target (`<os>-<arch>` as in Rust's `std::env::consts`, e.g. `windows-x86_64`,
`linux-x86_64`). Each target has an **update manifest** that the app's updater reads; the packages it announces
carry SHA-256 checksums for the package, for the program file inside it and for its companion files (the plugin
host `filemar-plugin-host`, which ships next to the program and is updated with it).

## Workflow

Windows and Linux are built on their own machines; both publish into the same Codeberg release `v<version>`.

1. **Build** with a version bump on one machine and commit the bumped `Cargo.toml` (the user pushes):
   `.\scripts\build.ps1` or `./scripts/build.sh` (`-Patch`/`--patch`, `-NoBump`/`--no-bump`).
2. **Package** on each OS from the same commit (the other machine builds with `-NoBump`/`--no-bump`, or
   `deploy` builds without a bump itself when `publish/` is empty):
   - Windows (PowerShell): `.\scripts\deploy.ps1 [-Build [-Patch|-NoBump]] -Notes "What is new"`
   - Linux: `./scripts/deploy.sh [--build [--patch|--no-bump]] --notes "What is new" [--appimage] [--deb]`
3. **Publish** each machine's `dist/`:
   - `python scripts/publish.py --codeberg` – creates the release `v<version>` if needed (body = notes) and uploads
     the packages, then the manifest. Needs `CODEBERG_TOKEN` (a Codeberg access token with `write:repository`).
     Assets of other targets in the release are left alone; an asset of the same name is replaced.
   - `python scripts/publish.py --share <folder>` – copies the packages into a folder (network share, web server
     directory), verifies their checksums there, copies the manifest last and then removes older packages of the
     same target.
   - `--dry-run` prints what would happen; `--repo owner/name` publishes to another repository.

Packages are always written before the manifest, so a client never sees a manifest whose package is incomplete.

## Artifacts (`dist/`)

| Target | File | Contents |
|---|---|---|
| Windows | `filemar-<v>-windows-<arch>.zip` | `filemar.exe`, `filemar-plugin-host.exe`, `install.ps1`, `README.md`, `SHA256SUMS.txt` at the root |
| Linux | `filemar-<v>-linux-<arch>.tar.gz` | folder `filemar-<v>/` with `filemar`, `filemar-plugin-host`, `install.sh`, `filemar.desktop`, `filemar.png`, `README.md`, `SHA256SUMS.txt` |
| Linux | `filemar-<v>-<arch>.AppImage` | built when `appimagetool` is found (`$APPIMAGETOOL` or `PATH`); `--appimage` requires it; both programs in `usr/bin/` |
| Linux | `filemar_<v>-1_<debarch>.deb` | with `--deb` (`cargo install cargo-deb`); installs both programs to `/usr/bin`, desktop file and icon under `/usr/share` |
| all | `filemar-update-<os>-<arch>.json` | the update manifest |

## Plugin packages

filemar's own plugins (`plugins/`) are released apart from filemar: `python scripts/plugins.py build` packs them into
`dist/plugins/` (`<id>-<version>-<os>-<arch>.zip` and the update file `<id>.json`), `python scripts/plugins.py
publish --codeberg` uploads them into the Codeberg release `plugins` (one release for all plugin versions; the
plugins' `update_url` points there). See `docs/plugins.md`.

## Release ZIPs from git (`scripts/release.sh`)

`./scripts/release.sh [<tag or commit>] [--tag] [--skip-tests] [--src-only]` builds from a clean `git archive`
export of the commit (default `HEAD`, which needs a clean working tree), so a release never contains uncommitted
changes. The version is the one in that commit's `Cargo.toml`. It writes into `dist/`:

- `filemar-<v>-linux-<arch>.zip`: folder `filemar-<v>/` with `filemar`, `filemar-plugin-host` (commits from
  before the plugin API have none), `install.sh`, `filemar.desktop`, `filemar.png`, `README.md`, `SHA256SUMS.txt`;
- `filemar-<v>-src.zip`: the source of the commit.

`--tag` creates the local annotated tag `v<version>` (Claude never pushes it). The build uses its own cache folder
`target/release-export`. The update manifest and the Codeberg upload stay with `deploy.sh` and `publish.py`.

## Installing on Linux (`install.sh`)

filemar is one program file plus its plugin host: besides libc they only load system libraries at run time
(Wayland or X11, xkbcommon, Vulkan optional). `install.sh` ships in the tarball and the ZIP and installs both
(without a `filemar-plugin-host` next to the program, filemar runs without plugins):

| Command | Installs to | Updates |
|---|---|---|
| `./install.sh` | `~/.local/bin`, menu entry and icon under `~/.local/share` | filemar updates itself |
| `sudo ./install.sh --system` | `/usr/local/bin`, `/usr/local/share` | by running a newer `install.sh` (`/usr/` counts as managed) |
| `./install.sh --prefix DIR` | `DIR/bin`, `DIR/share` | |

`--uninstall` removes it again (settings stay), `--binary FILE` installs another program file. The script checks
`SHA256SUMS.txt`, refuses programs built for another CPU, writes the desktop file with the full program path, and
names the missing libraries with the install command of the distribution (pacman, apt, dnf, zypper).

## Manifest format

```json
{
  "version": "0.2.0",
  "date": "2026-11-06",
  "notes": "Short text shown in the update notification",
  "packages": {
    "zip":      { "url": "filemar-0.2.0-windows-x86_64.zip", "size": 12345, "sha256": "…", "exe": "filemar.exe", "exe_sha256": "…",
                  "companions": [ { "path": "filemar-plugin-host.exe", "sha256": "…" } ] },
    "tarball":  { "url": "filemar-0.2.0-linux-x86_64.tar.gz", "size": 12345, "sha256": "…", "exe": "filemar-0.2.0/filemar", "exe_sha256": "…",
                  "companions": [ { "path": "filemar-0.2.0/filemar-plugin-host", "sha256": "…" } ] },
    "appimage": { "url": "filemar-0.2.0-x86_64.AppImage", "size": 12345, "sha256": "…", "exe": "", "exe_sha256": "…" }
  }
}
```

- A Windows manifest holds only `zip`; a Linux manifest holds `tarball` and, if built, `appimage`.
- `url` is relative to the manifest's own location (absolute URLs work too).
- `sha256` is the lowercase hex SHA-256 of the package, `exe_sha256` the one of the program file `exe` inside it
  (for the AppImage the package itself is the program, `exe` is empty and both checksums are equal).
- `companions` (optional) are files installed next to the program under their own file name, each with its
  SHA-256; the AppImage holds them inside and lists none.
- An update without checksums, or with a mismatch, is rejected.

## Install kinds and self-update

| Installed as | Updates itself | How |
|---|---|---|
| Windows ZIP | yes | the running `filemar.exe` is renamed to `filemar.exe.old`, the new one takes its place, filemar restarts with its tabs |
| Linux tarball | yes, when its folder is writable | the `filemar` file is replaced, then filemar restarts |
| AppImage | yes | the file in `$APPIMAGE` is replaced by the new AppImage |
| `.deb` / package under `/usr` | no | the package manager updates it; filemar only tells that a new version exists |

## Update sources

By default filemar looks at the latest release of `codeberg.org/dahead/FileMar`
(`GET /api/v1/repos/dahead/FileMar/releases/latest`, asset `filemar-update-<target>.json`). More sources – a
network share or an https folder holding the manifest (as made by `publish.py --share`), or the manifest's full
address – are added in **Settings → Updates**. All sources are checked; the newest version wins and unreachable
sources are skipped.

## In the app

- Checks run 20 s after the start and every 4 hours (Settings → Updates → "Check for updates automatically"),
  and on demand (Help → Check for updates, "Check now"). A found update shows in the status bar of every window
  ("Update to 0.2.0 available"); nothing is downloaded without asking. "Skip this version" hides it from automatic
  checks.
- "Update now" downloads the package next to the program (`<program>.download`; the program's folder must be
  writable), checks all checksums, writes the new program as `<program>.new` (and each companion as
  `<companion>.new`), and "Restart filemar now" swaps them in (`.old` keeps the old files until the next start
  removes them; a swap that fails halfway is undone) and restarts with all windows and tabs
  (`--wait-instance`). If the new program cannot be started, the old one is put back.
- Downloads go through the operating system, so no TLS stack with C code is built into filemar and the system's
  proxy settings and certificates apply: WinHTTP on Windows (automatic proxy, automatic logon on intranet
  servers), `curl` (or `wget`) on Linux. Shares are read directly.
- Code: core `update` (manifest, versions, checks, unpacking, swap), `Platform::{installation, download}`, and the
  app's `update/` (checking thread, download worker), `prefs/updates.rs`, `app/update_status.rs`.
