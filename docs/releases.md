# Releases and updates

filemar is released as packages per target (`<os>-<arch>` as in Rust's `std::env::consts`, e.g. `windows-x86_64`,
`linux-x86_64`). Each target has an **update manifest** that the app's updater reads; the packages it announces
carry SHA-256 checksums for the package and for the program file inside it.

## Workflow

Windows and Linux are built on their own machines; both publish into the same Codeberg release `v<version>`.

1. **Build** with a version bump on one machine, commit the bumped `Cargo.toml` and `Cargo.lock`, tag that commit
   `v<version>` and push both (the user pushes): `.\scripts\build.ps1 -Dist` or `./scripts/build.sh --dist` (patch
   bump; `-Minor`/`--minor`, `-NoBump`/`--no-bump`). Only a `dist` build bumps, and a failed build puts the version
   back, so no number is used up; a plain `build` (profile `release`, thin LTO, for our own tests) never bumps.
2. **Package** on each OS from the same commit (the other machine builds with `-Dist -NoBump`/`--dist --no-bump`,
   or `deploy` builds without a bump itself when `publish/` is empty). Packages are made only from a build with the
   profile `dist` (fat LTO; `build -Dist` / `--dist`, which `deploy -Build` / `--build` runs), under the version of
   the program in `publish/`; `deploy` refuses it when that is not the version in `Cargo.toml`:
   - Windows (PowerShell): `.\scripts\deploy.ps1 [-Build [-Minor|-NoBump]] -Notes "What is new"`
   - Linux: `./scripts/deploy.sh [--build [--minor|--no-bump]] --notes "What is new" [--appimage] [--deb]`
3. **Publish** each machine's `dist/`:
   - `python scripts/publish.py --codeberg` – signs the manifest (see "Signing"), creates the release `v<version>`
     on the tag of step 1 if needed (body = notes; without the tag on Codeberg it stops) and uploads the packages,
     then the signature and the manifest (a manifest published again is removed before its new signature goes up). Needs `CODEBERG_TOKEN` (a Codeberg access token with `write:repository`).
     Assets of other targets in the release are left alone; an asset of the same name is replaced.
   - `python scripts/publish.py --share <folder>` – signs the manifest, copies the packages into a folder (network
     share, web server directory), verifies their checksums there, copies the signature and the manifest last and
     then removes older packages of the same target.
   - `--dry-run` prints what would happen; `--repo owner/name` publishes to another repository.

Packages are always written before the manifest, so a client never sees a manifest whose package is incomplete.

## Signing

filemar takes an update only when its manifest is signed with the release key. The manifest names the SHA-256 of the package and of
every program file in it, so the one signature covers them. Without it the checksums would only detect a damaged
download: they come from the same server as the package.

- The **release key** is an Ed25519 SSH key used for nothing else. Make it once, with a passphrase:

  ```sh
  ssh-keygen -t ed25519 -C "filemar releases" -f ~/.ssh/filemar-release
  ```

  Windows (PowerShell): `ssh-keygen -t ed25519 -C "filemar releases" -f $HOME\.ssh\filemar-release`.
- The **public** half (`~/.ssh/filemar-release.pub`, one line) goes into `assets/update-key.pub` and is committed:
  it is compiled into filemar (`filemar_core::update::signature`). A build without a key there takes no updates.
  Several lines are several accepted keys (to change the key: ship a version that knows both, then sign with
  the new one).
- The **private** half never enters the repository. Both machines that publish need it: copy
  `~/.ssh/filemar-release` to the other one, or set `FILEMAR_SIGN_KEY` to where it lies (it may also name the
  `.pub` file when the private key is in the ssh-agent). Keep a backup: without the key, installed copies cannot
  be given another update (only a new download).
- `publish.py` signs with `ssh-keygen -Y sign -n filemar-update` (`scripts/signing.py`),
  writing `<file>.sig` next to the manifest, and stop when the signature does not verify against
  `assets/update-key.pub` (wrong key). `--dry-run` signs nothing. Claude never signs or publishes.
- The app reads `<manifest address>.sig` (for Codeberg: the asset `filemar-update-<target>.json.sig` of the
  release) once a manifest names a newer version, and refuses the update when the signature is missing, is for
  another purpose, was made with another key or does not match the manifest.
- Versions from before signing do not check; they update to the first signed version as before.

Besides the signature: update files and packages are only downloaded over **https** (also after redirects; `curl
--proto =https`, WinHTTP's default policy), an update file from the web cannot name a local or network path as
its package, and a download stops when it is larger than the size the signed file announces (1 GiB when it names
none). A share or folder the user enters as a source is read directly; its manifest must be signed too.

## Artifacts (`dist/`)

| Target | File | Contents |
|---|---|---|
| Windows | `filemar-<v>-windows-<arch>.zip` | `filemar.exe`, `install.ps1`, `README.md`, `SHA256SUMS.txt` at the root |
| Linux | `filemar-<v>-linux-<arch>.tar.gz` | folder `filemar-<v>/` with `filemar`, `install.sh`, `filemar.desktop`, `filemar.png`, `README.md`, `SHA256SUMS.txt` |
| Linux | `filemar-<v>-<arch>.AppImage` | built when `appimagetool` is found (`$APPIMAGETOOL` or `PATH`); `--appimage` requires it |
| Linux | `filemar_<v>-1_<debarch>.deb` | with `--deb` (`cargo install cargo-deb`); installs to `/usr/bin`, desktop file and icon under `/usr/share` |
| all | `filemar-update-<os>-<arch>.json` | the update manifest |
| all | `filemar-update-<os>-<arch>.json.sig` | its signature, written by `publish.py` |

## Release ZIPs from git (`scripts/release.sh`, `scripts/release.ps1`)

- Linux: `./scripts/release.sh [<tag or commit>] [--tag] [--skip-tests] [--src-only]`
- Windows (PowerShell): `.\scripts\release.ps1 [-Ref <tag or commit>] [-Tag] [-SkipTests] [-SrcOnly]`

Both build from a clean `git archive` export of the commit (default `HEAD`, which needs a clean working tree), so a
release never contains uncommitted changes. The version is the one in that commit's `Cargo.toml`. They write into
`dist/`:

- Linux `filemar-<v>-linux-<arch>.zip`: folder `filemar-<v>/` with `filemar`, `install.sh`, `filemar.desktop`,
  `filemar.png`, `README.md`, `SHA256SUMS.txt`;
- Windows `filemar-<v>-windows-<arch>.zip`: `filemar.exe`, `install.ps1`, `README.md`, `SHA256SUMS.txt` at the root (the same
  file name and layout as `deploy.ps1`'s package, which replaces it when run afterwards);
- `filemar-<v>-src.zip`: the source of the commit.

`--tag` / `-Tag` creates the local annotated tag `v<version>` (Claude never pushes it). The build uses its own cache folder
`target/release-export`. The update manifest and the Codeberg upload stay with `deploy.sh` and `publish.py`.

## Installing on Linux (`install.sh`)

filemar is a single program file: besides libc it only loads system libraries at run time (Wayland or X11,
xkbcommon, Vulkan optional). `install.sh` ships in the tarball and the ZIP:

| Command | Installs to | Updates |
|---|---|---|
| `./install.sh` | `~/.local/bin`, menu entry and icon under `~/.local/share` | filemar updates itself |
| `sudo ./install.sh --system` | `/usr/local/bin`, `/usr/local/share` | by running a newer `install.sh` (`/usr/` counts as managed) |
| `./install.sh --prefix DIR` | `DIR/bin`, `DIR/share` | |

`--uninstall` removes it again (settings stay), `--binary FILE` installs another program file. The script checks
`SHA256SUMS.txt`, refuses programs built for another CPU, writes the desktop file with the full program path, and
names the missing libraries with the install command of the distribution (pacman, apt, dnf, zypper).

## Installing on Windows (`install.ps1`)

The counterpart of `install.sh`, in the Windows ZIP. Run from PowerShell (blocked scripts:
`powershell -ExecutionPolicy Bypass -File .\install.ps1`); after `scripts\build.ps1` it also installs
`publish\filemar.exe` straight from `scripts\`:

| Command | Installs to | Updates |
|---|---|---|
| `.\install.ps1` | `%LOCALAPPDATA%\Programs\filemar` (settings stay in `%APPDATA%\filemar`) | filemar updates itself |
| `.\install.ps1 -System` (administrator) | `%ProgramFiles%\filemar` | by running a newer `install.ps1` |
| `.\install.ps1 -Prefix DIR` | `DIR` (no PATH change, no "Installed apps" entry) | |

It adds a Start menu entry, puts the folder on the PATH (`-NoPath` skips it) and lists filemar under "Installed
apps", whose uninstall runs the copy of `install.ps1` in the program folder. `-Uninstall` removes it again together
with "Start with Windows" and "Open folders with filemar" (settings stay), `-Binary FILE` installs another program
file. The script checks `SHA256SUMS.txt`, refuses programs built for another CPU, and replaces a running filemar by
moving it aside to `filemar.exe.old` (as an update does). It is ASCII only: Windows PowerShell 5.1 reads scripts
without BOM in the ANSI code page.

## Manifest format

```json
{
  "version": "0.2.0",
  "target": "linux-x86_64",
  "date": "2026-11-06",
  "notes": "Short text shown in the update notification",
  "packages": {
    "zip":      { "url": "filemar-0.2.0-windows-x86_64.zip", "size": 12345, "sha256": "…", "exe": "filemar.exe", "exe_sha256": "…" },
    "tarball":  { "url": "filemar-0.2.0-linux-x86_64.tar.gz", "size": 12345, "sha256": "…", "exe": "filemar-0.2.0/filemar", "exe_sha256": "…" },
    "appimage": { "url": "filemar-0.2.0-x86_64.AppImage", "size": 12345, "sha256": "…", "exe": "", "exe_sha256": "…" }
  }
}
```

- `target` is the target of the manifest (`windows-x86_64`, `linux-aarch64` …, the same as in its file name).
  It is signed with the rest, and filemar refuses a manifest of another target: a validly signed manifest of another
  architecture would install a program that cannot run.
- A Windows manifest holds only `zip`; a Linux manifest holds `tarball` and, if built, `appimage`.
- `url` is relative to the manifest's own location (absolute URLs work too).
- `sha256` is the lowercase hex SHA-256 of the package, `exe_sha256` the one of the program file `exe` inside it
  (for the AppImage the package itself is the program, `exe` is empty and both checksums are equal).
- `size` is the package's size in bytes; a download that is larger is stopped.
- An update without checksums, or with a mismatch, is rejected, and so is one whose manifest is not signed
  ("Signing").

## Install kinds and self-update

| Installed as | Updates itself | How |
|---|---|---|
| Windows ZIP | yes | the running `filemar.exe` is renamed to `filemar.exe.old`, the new one takes its place, filemar restarts with its tabs |
| Linux tarball | yes, when its folder is writable | the `filemar` file is replaced, then filemar restarts |
| AppImage | yes | the file in `$APPIMAGE` is replaced by the new AppImage |
| `.deb` / package under `/usr` | no | the package manager updates it; filemar only tells that a new version exists |

The old process quits only once the new program confirms that it runs: first thing in `main` it creates
`<program>.started` (the path comes in `FILEMAR_UPDATE_STARTED`). When the new program ends before that (a missing
library, a crash at once) or stays silent for 15 s, the old program is put back, the old process stays, and the
updates page says why. The new program removes `.old` and `.started` once it is up.

## Update sources

By default filemar looks at the latest release of `codeberg.org/dahead/FileMar`
(`GET /api/v1/repos/dahead/FileMar/releases/latest`, asset `filemar-update-<target>.json`). More sources – a
network share or an https folder holding the manifest and its signature (as made by `publish.py --share`), or the
manifest's full address – are added in **Settings → Updates**. All sources are checked; the newest version wins and unreachable
sources are skipped.

## In the app

- Checks run 20 s after the start and every 4 hours (Settings → Updates → "Check for updates automatically"),
  and on demand (Help → Check for updates, "Check now"). A found update shows in the status bar of every window
  ("Update to 0.2.0 available"); nothing is downloaded without asking. "Skip this version" hides it from automatic
  checks.
- "Update now" downloads the package next to the program (`<program>.download`; the program's folder must be
  writable), checks both checksums, writes the new program as `<program>.new`, and "Restart filemar now" swaps it
  in (`<program>.old` keeps the old one until the next start removes it) and restarts with all windows and tabs
  (`--wait-instance`). If the new program cannot be started, the old one is put back.
- Downloads go through the operating system, so no TLS stack with C code is built into filemar and the system's
  proxy settings and certificates apply: WinHTTP on Windows (automatic proxy, automatic logon on intranet
  servers), `curl` (or `wget`) on Linux. Shares are read directly.
- Code: core `update` (manifest, versions, checks, unpacking, swap), `Platform::{installation, download}`, and the
  app's `update/` (checking thread, download worker), `prefs/updates.rs`, `app/update_status.rs`.
