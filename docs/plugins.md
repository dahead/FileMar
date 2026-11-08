# Plugins

filemar plugins are native libraries (`.dll` on Windows, `.so` on Linux) with a C ABI. They run in a separate
process, `filemar-plugin-host`, never inside filemar: a crashing or hanging plugin takes down only the host, filemar
restarts it, disables the plugin that caused it and loads the others again. Plugins run with the user's full rights.

Status: phase 22 (see `PLAN.md`). API version **0.2** – unstable while the major is 0. Done: the ABI, the Rust SDK,
the host process and filemar's supervisor of it, and filemar's side: plugin commands in the command palette,
Tools → Plugins, shortcuts and the context menus, the message when a plugin is turned off, shipping the host,
Settings → Plugins (install, remove, on / off, log, updates). API 0.2 (what the Git and Blu-ray plugins need):
status messages, folder events, list columns, item marks with per-folder data (column text, name color, status
bar text), icons for drive kinds, context menu entries for drive kinds. Next: the reference plugins; API 0.3 for
File tags (sort keys, group-by, quick filters, virtual folders, sidebar entries).

| Version | Adds |
|---|---|
| 0.1 | commands, context menu entries, log, storage folder, language |
| 0.2 | `show_status`, `subscribe` + `FmPluginApi::event` (folder events), `register_column`, `register_mark`, `set_folder_data` / `clear_folder_data`, `register_icon` (drive icons), `FmMenuItem::drive_kinds` |

A plugin built for an older minor keeps working: the host reads every struct up to its `size` (fields a plugin
does not know are zero) and a plugin table without `event` gets no events (tested with a raw 0.1 plugin).

## Crates

| Crate | What |
|---|---|
| `filemar-plugin-api` | The public API: `abi` (the C ABI, `#[repr(C)]`) and a safe Rust SDK (`Plugin`, `Host`, `export_plugin!`). No dependencies; every plugin links it. |
| `filemar-plugin-host` | The host binary (`runtime`: loads libraries with `libloading`, one thread per plugin, implements `FmHostApi`), filemar's side (`client`: `PluginHost`, supervisor, blame), `manifest` and the internal IPC `protocol`. |

## In filemar

- **Folders:** `<config>/plugins/<folder>/` holds an installed plugin, `<config>/plugin-data/<id>/` its data
  (`<config>` is filemar's config folder, `FILEMAR_CONFIG_DIR`). The plugin folder is read once at start, on a
  worker thread. The host process (`filemar-plugin-host`, next to the `filemar` program) starts only while at
  least one plugin should run; the self-test (`FILEMAR_BENCH`) runs without plugins.
- **Commands** get filemar's id `plugin.<plugin id>.<command id>`. They show in the command palette (Ctrl+P and
  Ctrl+Shift+P, `<plugin name> › <title>`) and in Tools → Plugins (a submenu per plugin when there are several).
  A plugin's default shortcut counts only where no built-in command, no shortcut the user set and no plugin loaded
  earlier has the keys; the user's shortcut for the id in the settings (`shortcuts`, GPUI notation) wins.
- **Context menu entries** appear in a group of their own above Properties: `FILES` / `FOLDERS` when every
  selected item is such an item (files also need one of the item's `extensions`, if it names any), `BACKGROUND`
  in the free space of a list, `DRIVES` for drives in This PC and the navigation pane (with `drive_kinds` only
  for those kinds: fixed, removable, optical, network; several drives in This PC must all be of one such kind),
  `SIDEBAR` for the other navigation pane entries (not for virtual folders such as the trash). Linux reports a
  mounted disc (`udf` / `iso9660` or `/dev/sr*` below `/media` or `/run/media`) as an optical drive.
- **Invocation:** from the list, `folder` is the list's folder, `selection` the selected items and `focused` the
  current item; from the navigation pane, `selection` is the entry and `folder` its parent. Commands never run
  on the UI thread; filemar only waits for the answer (`CallDone`).
- **Folder events and data (0.2):** a plugin that subscribed to `EVENT_FOLDER` gets an event when a list shows a
  folder (`FOLDER_SHOWN`), the user refreshes it (`FOLDER_REFRESHED`) or the watcher sees items change
  (`FOLDER_CHANGED`) – real folders only, not virtual folders, archives or search results; right after
  subscribing it gets the folders shown at that moment. It answers whenever it is ready with `set_folder_data`
  for the whole folder: a mark id per item name and a status bar text. filemar keeps that data (256 folders, the
  least recently set go first), shares it with the lists showing the folder and paints from it; nothing is asked
  per row. A mark shows its `text` in its column (in its color, its `label` as tooltip) and, with
  `MARK_COLOR_NAME`, colors the item's name in every view (the first plugin that colors a name wins). Status bar
  texts follow the list's own (`·` separated). Events count as calls: a plugin that does not return from
  `event` in time hangs the host and is turned off.
- **Columns (0.2)** of a plugin show in the details view in the folders it has data for (even without marks),
  after the built-in columns. The column menu (right click on the header) lists them below the built-in ones
  (hide / show: setting `hidden_plugin_columns`); dragging one puts it after the built-in column left of it
  (`plugin_column_after`); widths are kept like the built-in ones (`column_widths`, key
  `plugin.<plugin id>.<column id>`). Plugin columns do not sort.
- **Drive icons (0.2):** an icon registered with `drive_kinds` replaces the folder icon of those drives in the
  navigation pane and in This PC (straight RGBA up to 256 × 256, scaled down; the first plugin icon for a kind
  wins).
- **Messages:** `show_status` puts a short text into the status bar of the most recently used window (as an error
  for `LOG_ERROR` / `LOG_WARN`); a failed command shows "“<title>” failed: <the error it logged>" in the status bar of the window
  it ran in; a plugin that did not start shows why in the status bar. A plugin that crashed or hung the host is
  turned off (settings `plugins_off`: `Crashed` / `Hung`; `User` for plugins the user turned off) and stays off
  across restarts; a dialog names it and offers "Turn it on again". The log of each plugin (its last 200 lines)
  is kept in memory for Settings → Plugins; errors and warnings also go to stderr.
- **Settings → Plugins** lists every installed plugin with an on / off check box (off: `plugins_off` = `User`),
  version and state (running, off, turned off after a crash or hang, not compatible, did not start, damaged
  manifest); its details show description, author, web site, folders, its commands with their shortcuts, the
  update state and its log (newest line first). "Add plugin …" opens the system's file dialog for a package (a ZIP)
  or a `plugin.toml`; the file is unpacked into a staging folder and checked (manifest, compatible, library
  present), then a card shows name, version, author, web site and the warning that a plugin runs with the user's
  rights, with "Install" (or "Replace version x" for an installed id). "Remove" moves the plugin's folder to the
  trash (its data folder stays). The keyboard shortcuts page lists the plugin commands in a section of their own.
- **Changing files while filemar runs** (`plugins/manage.rs`): a loaded library cannot be replaced (Windows locks
  it; on Linux a Rust library stays mapped after `dlclose`, and loading the same path again would give the old
  code), so installing, replacing and removing first stop the host: filemar sends an empty plugin list, the
  supervisor ends the host process and answers `HostEvent::Idle`, a worker swaps the folders (old one renamed
  aside, new one renamed in, old one deleted; undone if the rename fails) and scans the plugin folder again, and
  the host starts with the new set. Unfinished installs live in dot folders (`.staging-*`, `.old-*`,
  `.download-*`) that the scan skips and the next start removes.

## A plugin's folder

```
<config>/plugins/<folder>/
    plugin.toml
    libtags.so | tags.dll
```

`plugin.toml`:

```toml
id = "tags"                 # ASCII letters, digits, _ - . (max 64); unique
name = "File tags"
version = "1.0.0"
author = "…"                # optional
description = "…"           # optional
url = "https://…"           # optional, home page
update_url = "https://…"    # optional
api = "0.2"                 # plugin API the plugin needs (major.minor)
library = "tags"            # file name without lib prefix / .so / .dll
platforms = ["linux", "windows"]
```

A plugin needing a newer minor (or another major) than filemar offers is not loaded. The plugin's data lives in its
own storage folder (handed over by the host; kept across updates).

## Distributing a plugin

A **package** is a ZIP holding the plugin's folder – `plugin.toml` and the library – at its root or inside one
folder (`tags/plugin.toml`, `tags/libtags.so`). Users install it with Settings → Plugins → Add plugin …; it lands in
`<config>/plugins/<id>/`. One package per platform (the library differs).

**Updates:** `update_url` (a web address or a file path) names a JSON file with the newest version:

```json
{
  "version": "1.2.0",
  "notes": "What changed",
  "packages": {
    "linux-x86_64":   { "url": "tags-1.2.0-linux-x86_64.zip",   "sha256": "…", "size": 123456 },
    "windows-x86_64": { "url": "tags-1.2.0-windows-x86_64.zip", "sha256": "…", "size": 123456 }
  }
}
```

Keys are `<os>-<arch>` as in filemar's own releases; `url` is absolute or relative to the JSON file; `sha256` (of
the ZIP) is required, `size` and `notes` are optional. A version not newer than the installed one, or no package
for the platform, means no update. Settings → Plugins checks with "Check for updates" (all plugins) or "Check for
updates" in a plugin's details, and – with "Check for plugin updates when filemar starts" (setting
`check_plugin_updates`, off by default) – once after the start, saying in the status bar when updates were found.
"Update to x" downloads the ZIP, verifies the checksum and that it is the same plugin id, and installs it like a
new package (host stopped and started again; filemar keeps running).

## Writing a plugin in Rust

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
filemar-plugin-api = { path = "…/crates/filemar-plugin-api" }
```

```rust
use filemar_plugin_api::{Command, Host, Invocation, MenuItem, MenuTargets, Plugin};

struct Hello { host: Host }

impl Plugin for Hello {
    fn load(host: Host) -> Result<Self, String> {
        host.register_command(&Command { id: "greet", title: "Say hello", ..Command::default() })
            .map_err(|e| e.to_string())?;
        host.register_menu_item(&MenuItem {
            id: "greet-menu", command: "greet", targets: MenuTargets::ITEMS, ..MenuItem::default()
        }).map_err(|e| e.to_string())?;
        Ok(Hello { host })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        let n = invocation.selection().len();
        self.host.show_status(&format!("Hello to {n} items"), false);
        Ok(())
    }
}

filemar_plugin_api::export_plugin!(Hello);
```

Marks per folder (API 0.2), as a Git plugin would do it:

```rust
use filemar_plugin_api::{Align, Color, Column, Event, Events, FolderData, Host, Mark, Plugin};

struct Status { host: Host }

impl Plugin for Status {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_column(&Column { id: "state", title: "Git", width: 44, align: Align::Center, ..Column::default() })
            .map_err(e)?;
        host.register_mark(&Mark {
            id: "modified", column: "state", text: "M", label: "Modified",
            color: Color::rgb(0xD29922), color_name: true,
        }).map_err(e)?;
        host.subscribe(Events::FOLDER).map_err(e)?;
        Ok(Status { host })
    }

    fn event(&mut self, event: &Event<'_>) {
        let Event::Folder { folder, .. } = *event else { return };
        let (host, folder) = (self.host, folder.to_owned());
        // Return at once; read the folder's state on a thread of your own.
        std::thread::spawn(move || {
            let marks = [("lib.rs", "modified")];
            let _ = host.set_folder_data(&FolderData { folder: &folder, marks: &marks, status: "Git: main" });
        });
    }
}

filemar_plugin_api::export_plugin!(Status);
```

A plugin that hands `Host` to threads of its own must stop them in its `Drop` (the host table is invalid after
`shutdown`). Plugins run with the user's rights: they start programs (`git`, `mpv`) with the standard library.

`crates/filemar-plugin-host/tests/fault-plugin` is a complete (test) plugin: commands `ok` (with a status
message), `fail`, `crash` and `hang`, context menu entries for `ok` (files and folders, optical drives) and `fail`
(background); and from API 0.2 a column "Fault" with a mark for `.txt` files (green names, status bar text "Fault
plugin: n text files") and a disc icon for optical drives. To try it in filemar, build it
(`cargo build --manifest-path crates/filemar-plugin-host/tests/fault-plugin/Cargo.toml`) and put
`libfilemar_fault_plugin.so` with a `plugin.toml` (`library = "filemar_fault_plugin"`) into a folder below
`<config>/plugins/`.

## Writing a plugin in another language

Export two C functions (see `crates/filemar-plugin-api/src/abi.rs` for every type and rule):

```c
uint32_t filemar_plugin_api_version(void);                       // (major << 16) | minor
const FmPluginApi *filemar_plugin_init(const FmHostApi *host);   // null: did not start
```

- Strings are `FmStr { const uint8_t *ptr; size_t len; }`, UTF-8, not NUL-terminated, borrowed for the call.
- Lists (`FmStrList`) and pixels (`FmIcon::rgba`) are borrowed for the call too; the host copies them.
- Every struct passed by pointer starts with `size_t size`; later minor versions only append fields.
- The host calls the plugin's functions from one thread at a time; the plugin may call the host's from any thread
  until `shutdown` returns. Calls must return quickly – after a few seconds the host counts as hung, is killed and
  the plugin disabled. Never let exceptions unwind across the ABI.

## Crashes and hangs

filemar tracks every request it sent to the host (load, command, unload) with a deadline (`client::Timeouts`:
connect 5 s, load 10 s, call 5 s). When the host dies, the plugins with a request in flight are the suspects: a single
suspect is disabled at once; with several, each gets a strike and two strikes disable. A late answer kills the host
and disables the plugin that is late. A crash on a plugin's own thread outside any call has no suspect; the host is
just restarted. After three restarts within a minute the host stays off until the plugin list changes. filemar gets
all of this as `client::HostEvent`s (`HostLost`, `Disabled`, `Stopped`, …) and removes the contributions. An empty
plugin list ends the host (waiting until the process is gone) and is answered with `Idle`.

## Shipping

`filemar-plugin-host` ships next to `filemar` in every package (Windows ZIP, Linux tarball and release ZIP,
AppImage under `usr/bin/`, `.deb` in `/usr/bin`); `install.sh` installs both. The self-update replaces both
together (the manifest lists the host under `companions`, see `docs/releases.md`): a host of another build is
refused by the handshake. Build both with `cargo build` at the workspace root (or `-p filemar -p
filemar-plugin-host`); `cargo run -p filemar` builds only filemar.

## Tests

`cargo test -p filemar-plugin-host`: unit tests, the runtime with SDK plugins linked into the test (0.2: columns,
marks, icons, events, folder data; a raw 0.1 plugin that must keep working), and
`tests/host_process.rs` with the real host process and the fault plugin (built into `target/tmp/fault-plugin` by
the test itself: commands `ok`, `crash`, `hang`, a folder event answered from the plugin's thread; a storage
folder named `crash-on-load` / `hang-on-load` fails while loading).
