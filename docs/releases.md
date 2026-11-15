# Releases and updates

filemar is released as packages per target (`<os>-<arch>` as in Rust's `std::env::consts`, e.g. `windows-x86_64`,
`linux-x86_64`). Each target has an **update manifest** that the app's updater reads; the packages it announces
carry SHA-256 checksums for the package, for the program file inside it and for its companion files (the plugin
host `filemar-plugin-host`, which ships next to the program and is updated with it).

## Workflow

Windows and Linux are built on their own machines; both publish into the same Codeberg release `v<version>`.

1. **Set the version** by hand in `[workspace.package]` of `Cargo.toml` and commit it (the user pushes); no script
   changes it. **Build** on each OS from that commit: `.\scripts\build.ps1 -Dist` or `./scripts/build.sh --dist` (cargo profile
   `dist`, fat LTO; the deploy scripts pack nothing else).
2. **Package** the build (`publish/`) on each OS:
   - Windows (PowerShell): `.\scripts\deploy.ps1 -Notes "What is new"`
   - Linux: `./scripts/deploy.sh --notes "What is new" [--appimage] [--deb]`
3. **Publish** each machine's `dist/`:
   - `python scripts/publish.py --codeberg` – signs the manifest (see "Signing"), creates the release `v<version>`
     if needed (body = notes) and uploads the packages, then the signature and the manifest. Needs `CODEBERG_TOKEN` (a Codeberg access token with `write:repository`).
     Assets of other targets in the release are left alone; an asset of the same name is replaced.
   - `python scripts/publish.py --share <folder>` – signs the manifest, copies the packages into a folder (network
     share, web server directory), verifies their checksums there, copies the signature and the manifest last and
     then removes older packages of the same target.
   - `--dry-run` prints what would happen; `--repo owner/name` publishes to another repository.

Packages are always written before the manifest, so a client never sees a manifest whose package is incomplete.

## Signing

filemar takes an update only when its manifest is signed with the release key; a plugin's update file likewise
(with the key in the plugin's `plugin.toml`, `update_key`). The manifest names the SHA-256 of the package and of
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
- `publish.py` and `plugins.py publish` sign with `ssh-keygen -Y sign -n filemar-update` (`scripts/signing.py`),
  writing `<file>.sig` next to the manifest or update file, and stop when the signature does not verify against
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
| Windows | `filemar-<v>-windows-<arch>.zip` | `filemar.exe`, `filemar-plugin-host.exe`, `install.ps1`, `README.md`, `SHA256SUMS.txt` at the root, filemar's own plugins in `plugins/<id>/` |
| Linux | `filemar-<v>-linux-<arch>.tar.gz` | folder `filemar-<v>/` with `filemar`, `filemar-plugin-host`, `install.sh`, `filemar.desktop`, `filemar.png`, `README.md`, `SHA256SUMS.txt`, filemar's own plugins in `plugins/<id>/` |
| Linux | `filemar-<v>-<arch>.AppImage` | built when `appimagetool` is found (`$APPIMAGETOOL` or `PATH`); `--appimage` requires it; both programs in `usr/bin/`, the plugins in `usr/lib/filemar/plugins/` |
| Linux | `filemar_<v>-1_<debarch>.deb` | with `--deb` (`cargo install cargo-deb`); installs both programs to `/usr/bin`, the plugins to `/usr/lib/filemar/plugins`, desktop file and icon under `/usr/share` |
| all | `filemar-update-<os>-<arch>.json` | the update manifest |
| all | `filemar-update-<os>-<arch>.json.sig` | its signature, written by `publish.py` |

## Plugin packages

filemar's own plugins (`plugins/`) come with filemar: `scripts/build.*` builds them into `publish/plugins/<id>/`
(`python scripts/plugins.py stage DIR`), and every package above carries them. They are installed with the program
and off until the user turns them on in Settings → Plugins, or the setup turned them on (`install.sh
--enable-plugins`, `install.ps1 -EnablePlugins`: `setup.toml` with `enabled = true` in the plugin folder). Where the
program looks for them: `<prefix>/lib/filemar/plugins` when the program is in a `bin` folder, else `plugins` next
to it.

They are also released on their own, as updates: `python scripts/plugins.py build` packs them into
`dist/plugins/` (`<id>-<version>-<os>-<arch>.zip` and the update file `<id>.json`), `python scripts/plugins.py
publish --codeberg` uploads them into the Codeberg release `plugins` (one release for all plugin versions; the
plugins' `update_url` points there). See `docs/plugins.md`.

## Release ZIPs from git (`scripts/release.sh`)

`./scripts/release.sh [<tag or commit>] [--tag] [--skip-tests] [--src-only]` builds from a clean `git archive`
export of the commit (default `HEAD`, which needs a clean working tree), so a release never contains uncommitted
changes. The version is the one in that commit's `Cargo.toml`. It writes into `dist/`:

- `filemar-<v>-linux-<arch>.zip`: folder `filemar-<v>/` with `filemar`, `filemar-plugin-host` (commits from
  before the plugin API have none), `install.sh`, `filemar.desktop`, `filemar.png`, `README.md`, filemar's own
  plugins in `plugins/<id>/` (commits before `plugins.py stage` have none), `SHA256SUMS.txt`;
- `filemar-<v>-src.zip`: the source of the commit.

`--tag` creates the local annotated tag `v<version>` (Claude never pushes it). The build uses its own cache folder
`target/release-export`. The update manifest and the Codeberg upload stay with `deploy.sh` and `publish.py`.

## Installing on Linux (`install.sh`)

filemar is one program file plus its plugin host: besides libc they only load system libraries at run time
(Wayland or X11, xkbcommon, Vulkan optional). `install.sh` ships in the tarball and the ZIP and installs both
(without a `filemar-plugin-host` next to the program, filemar runs without plugins) and filemar's own plugins
(`plugins/` next to the program) into `lib/filemar/plugins`:

| Command | Installs to | Updates |
|---|---|---|
| `./install.sh` | `~/.local/bin`, `~/.local/lib/filemar`, menu entry and icon under `~/.local/share` | filemar updates itself |
| `sudo ./install.sh --system` | `/usr/local/bin`, `/usr/local/lib/filemar`, `/usr/local/share` | by running a newer `install.sh` (`/usr/` counts as managed) |
| `./install.sh --prefix DIR` | `DIR/bin`, `DIR/lib/filemar`, `DIR/share` | |

`--enable-plugins` turns the plugins that come with filemar on for every user of the install (a user's own choice
in Settings → Plugins wins; without the flag an earlier choice stays, a new install has them off).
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
                  "companions": [ { "path": "filemar-plugin-host.exe", "sha256": "…" } ],
                  "plugin_files": [ { "path": "plugins/git/plugin.toml", "sha256": "…" }, … ] },
    "tarball":  { "url": "filemar-0.2.0-linux-x86_64.tar.gz", "size": 12345, "sha256": "…", "exe": "filemar-0.2.0/filemar", "exe_sha256": "…",
                  "companions": [ { "path": "filemar-0.2.0/filemar-plugin-host", "sha256": "…" } ],
                  "plugin_files": [ { "path": "filemar-0.2.0/plugins/git/plugin.toml", "sha256": "…" }, … ] },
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
- `plugin_files` (optional) are the files of the plugins that come with filemar (`[<top>/]plugins/<id>/<path>`),
  installed below the program's plugin folder (`<prefix>/lib/filemar/plugins` for a program in a `bin` folder, else
  `plugins` next to it), each with its SHA-256. Versions of filemar before this field ignore it (they update the
  program and the host only). The AppImage holds them inside.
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
  writable), checks all checksums, writes the new program as `<program>.new` (and each companion and plugin file
  as `<file>.new`; a tarball is read once for all of them), and "Restart filemar now" swaps them in (`.old` keeps the old files until the next start
  removes them; a swap that fails halfway is undone) and restarts with all windows and tabs
  (`--wait-instance`). If the new program cannot be started, the old one is put back.
- Downloads go through the operating system, so no TLS stack with C code is built into filemar and the system's
  proxy settings and certificates apply: WinHTTP on Windows (automatic proxy, automatic logon on intranet
  servers), `curl` (or `wget`) on Linux. Shares are read directly.
- Code: core `update` (manifest, versions, checks, unpacking, swap), `Platform::{installation, download}`, and the
  app's `update/` (checking thread, download worker), `prefs/updates.rs`, `app/update_status.rs`.
