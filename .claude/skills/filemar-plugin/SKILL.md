---
name: filemar-plugin
description: Basic knowledge for developing filemar plugins next to the core – workflow, public plugin API (Rust SDK and C ABI), plugin.toml manifest, i18n, threading rules, build, packaging and tests. Load before planning, writing, reviewing or changing a plugin in plugins/ or the plugin API (crates/filemar-plugin-api).
---

# filemar plugin development

A filemar plugin is a native library (`.so` on Linux, `.dll` on Windows) with a C ABI. It runs in the separate
process `filemar-plugin-host`, never inside filemar: a crash or hang takes down only the host, filemar restarts it
and disables the plugin. Plugins run with the user's full rights.

## Workflow (user's rule)

1. Check whether the plugin is possible with the **current** API (`crates/filemar-plugin-api`).
2. If not: propose the API changes to the user – no core change without approval.
3. After approval: change the core / API first.
4. Then update this skill (API version, new calls).
5. Then build the plugin (a code-changing agent works in a worktree).

No `cargo build/test/clippy` without the user's approval.

## API version

Current: **0.8** (`API_MAJOR` / `API_MINOR` in `crates/filemar-plugin-api/src/abi/mod.rs`). The host also runs
plugins built for an older minor of the same major down to `API_MINOR_MIN` (today 0.8) unchanged (`abi::host_runs`):
they use only what their version knows.

Changing the API:
- additions → bump `API_MINOR`; a breaking change (field moved or removed, changed meaning) → raise
  `API_MINOR_MIN` (while the major is 0) or `API_MAJOR`;
- changing the IPC messages between filemar and the host → bump `PROTOCOL_REVISION` (`filemar-plugin-host`);
- raise `api = "x.y"` only in the plugins that use the new calls – the others keep running without a rebuild;
- add a row to the version table in `docs/plugins.md`;
- ABI rules: every struct passed by pointer and every array element starts with `size` (new fields only at the
  end, arrays walked by the element's `size`); strings are `FmStr` (UTF-8, not NUL-terminated, borrowed for the
  call); no panic or exception may cross the ABI;
- old plugins: a new field must mean the old behavior when it is zero (an older plugin's smaller struct reads it
  as zero); a struct that grows moves out of the `growable!` list in `abi/elements.rs` into its own
  `unsafe impl Growable` with `MIN_SIZE = offset_of!(Struct, first_new_field)`; a new event is left out of
  `abi::events_of` for older minors; new `PROVIDE_*` reasons and flags go only to plugins built for the version
  that has them.

## Layout of one of filemar's plugins

```
plugins/<id>/
    Cargo.toml        # cdylib, depends only on filemar-plugin-api; version == plugin.toml's
    plugin.toml
    i18n/de.po        # German texts of the plugin (not in core i18n)
    src/lib.rs
```

`plugins/*` is a workspace member by glob; `scripts/plugins.py` finds every `plugins/*/plugin.toml` itself.

`Cargo.toml`:

```toml
[package]
name = "filemar-<id>-plugin"
version = "1.0.0"
edition.workspace = true
rust-version.workspace = true
repository.workspace = true
publish = false

[lib]
name = "filemar_<id>"          # with '-' replaced by '_'
crate-type = ["cdylib"]

[dependencies]
filemar-plugin-api = { path = "../../crates/filemar-plugin-api" }
```

`plugin.toml`:

```toml
id = "<id>"                    # ASCII letters, digits, _ - . (max 64), unique
name = "Readable name"
version = "1.0.0"              # same as Cargo.toml
author = "filemar"
description = "One or two sentences: what it shows / does, what it needs."
url = "https://codeberg.org/dahead/FileMar"
update_url = "https://codeberg.org/dahead/FileMar/releases/download/plugins/<id>.json"
api = "0.8"
library = "filemar_<id>"       # file name without lib prefix / .so / .dll
platforms = ["linux", "windows"]
```

`update_key` is written by `plugins.py build` (filemar's release key), never by hand.

`i18n/de.po` – a gettext catalog, the English text is the key (`Language` and `Plural-Forms` in the header;
`cargo test` checks the header and that the `{}` placeholders agree):

```po
# German texts of the … plugin.
msgid ""
msgstr ""
"Language: de\n"
"Content-Type: text/plain; charset=UTF-8\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

msgid "Only the beginning of the file is shown."
msgstr "Nur der Anfang der Datei wird angezeigt."
```

In code: `host.translate("English text")` (returns the text itself when untranslated). Every visible text needs
a German entry.

## Rust SDK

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

`Plugin` trait: `load` (register everything, keep `host`), `invoke` (commands), `event` (subscribed events),
`provide` (answers providers and virtual folders). All default to "nothing" except `load`.

`Host` calls, by file in `crates/filemar-plugin-api/src/host/` (rustdoc there is the exact reference):

| File | Calls |
|---|---|
| `mod.rs` | `register_command`, `register_menu_item`, `register_column`, `register_mark`, `register_icon`, `set_folder_data` / `clear_folder_data`, `subscribe`, `show_status`, `translate`, `language`, `storage_dir`, `log` / `info` / `warn` / `error`, `unregister`, `api_version`, `app_version` |
| `ui.rs` | `register_button`, `register_toolbar`, `register_menu_bar_item`, `register_status_item` / `set_status_item`, `register_provider`, `register_setting` / `setting` / `setting_bool` / `set_setting`, `show_dialog` |
| `places.rs` | `register_sidebar_section` / `set_sidebar_entries`, `register_virtual_folder`, `virtual_path`, `plugin_id` |
| `info.rs` | `list`, `windows`, `theme`, `clipboard` / `set_clipboard` |
| `select.rs` | `select`, `selection`, `selections`, `paths` |
| `actions.rs` | `navigate`, `open`, `refresh`, `notify`, `progress_start` / `progress_update` / `progress_end` / `progress_cancelled` |
| `ops.rs` | `file_operation` (filemar's engine: conflicts, progress, undo), `cancel_operation`, `undo`, `redo`, `trash` |
| `tabs.rs` | `tab_action`, `window_action` |
| `general.rs` | `commands`, `run_command`, `start_search`, `show_properties`, `open_with`, `open_terminal`, `terminal_send`, `set_favorite`, `show_preview` |

Provider kinds (`ProviderKind`): `Icon`, `Thumbnail`, `Preview` (`Provided::Document`), `Properties`, `Folder`
(virtual folders, `Provided::Items`), `Viewer` (a file's own tab, 0.7: `Provided::Text { text, editable, caption }`;
`ProvideReason::Save` hands over the edited text, answered with `Provided::Saved` or `Provided::Error`).

Opening a file's tab from a plugin (0.8): `host.navigate(path, NavTarget::NewTab, None)` (or `Current`) with the
path of a file that a running viewer provider shows opens the file's own tab; a tab already showing that file is
activated and reads it again. A viewer plugin offers this with a command plus a `MenuItem` limited to its file types:

```rust
host.register_command(&Command { id: "open-tab", title: "Open in tab", ..Command::default() })?;
host.register_menu_item(&MenuItem {
    id: "open-tab-menu", command: "open-tab", targets: MenuTargets::FILES, extensions: &["md"], ..MenuItem::default()
})?;
// invoke: for each selected path → host.navigate(path, NavTarget::NewTab, None)
```

One plugin may register several providers (e.g. `Preview` and `Viewer` for the same extensions).

## Rules

- **Calls must return quickly.** `load`, `invoke`, `event` and `provide` run on the plugin's thread, one at a time;
  after a few seconds (call 5 s, load 10 s) the host counts as hung and the plugin is disabled. Long work (reading
  folders, running programs, hashing) goes on a thread of the plugin's own; the plugin may call `Host` from any
  thread until it is dropped.
- Dialogs, file operations and progress cards return an id; the answer arrives later as an `Event`.
- Performance as in the core: read as little as possible (file headers, not whole files), cache per folder,
  re-read only the items a folder event names, coalesce events that pile up, skip cloud placeholders.
- No `unwrap()` in plugin code; errors go to the log or the status bar in plain words.
- Plugin data only in `host.storage_dir()` (kept across updates).
- Platform differences inside the plugin are allowed (`#[cfg(windows)]`), but it must build and work on both
  platforms listed in `platforms`.
- Project rules hold here too: US English, max 600 lines per file, `rustfmt` max_width 120.
- After adding or changing a plugin: update its row in the plugins table of `docs/plugins.md`.

## Build, package, test

```sh
python scripts/plugins.py stage DIR [ID ...]               # release build unpacked into DIR/<id>/ (build.* → publish/plugins/)
python scripts/plugins.py build [--install DIR] [ID ...]   # release build → dist/plugins/<id>-<ver>-<os>-<arch>.zip + <id>.json
make plugins / make install-plugins ARGS="<id>"            # Linux wrappers
python scripts/plugins.py publish --codeberg --dry-run     # Claude: only ever with --dry-run
```

- Headless check on Linux: `scripts/plugins.py build --install "$(scripts/headless.sh dir)/config/plugins" <id>`,
  then `scripts/headless.sh run` / `shot` / `key` / `click` – never on the user's desktop.
- API / host tests: `cargo test -p filemar-plugin-host` (builds `tests/fault-plugin` into `target/tmp`); filemar's
  side: self-test group `plugins` (`FILEMAR_BENCH_ONLY=plugins`).
- A plugin's own pure logic gets unit tests in its crate.
- Updates are signed with filemar's release key by `plugins.py`; Claude never creates, reads or uses the private key.
