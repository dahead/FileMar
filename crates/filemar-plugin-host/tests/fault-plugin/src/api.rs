//! The command `api`: filemar's self-test (`FILEMAR_BENCH_ONLY=plugins`) drives API 0.5 through it. Each run reads
//! one call from `<storage>/api-request` (fields separated by tabs) and writes `<storage>/api-reply`: a first line
//! `ok <TAB> <value> <TAB> <microseconds>` or `err <TAB> <message>`, then data lines. A file operation's result
//! arrives later as `<storage>/api-op-<id>` (`done`, `failed <TAB> <errors>` or `cancelled`).
//!
//! Calls (see `crates/filemar/src/bench/checks/plugins*.rs` for their use):
//! - `op <kind> <conflict> <select 0|1> <args…>`: a file operation ([`crate::api_ops`]), value: its id;
//! - `cancel <id>`, `undo`, `redo`, `trash` (data: `id <TAB> original path`);
//! - `select <mode> <what> <folder|-> <focus|-> <paths or pattern…>`, value: the matched count;
//! - `navigate-select <folder> <path…>`: navigate the active list, then select at once (no wait in between);
//! - `navigate-tab <path>`: navigate to `path` in a new tab (API 0.8: a `.fault` file opens in its own tab);
//! - `selection` (value: the focused path, data: the selected paths), `list` (value: items, data: names);
//! - `windows` (data: `window <TAB> tab id <TAB> folder <TAB> pinned <TAB> group id <TAB> group <TAB> view`);
//! - `tab <tab id|0> <action> <args…>` ([`tab_action`]), value: a new group's id;
//! - `run <command id>`, `all <folder>` (the virtual folder "All files" lists `folder`);
//! - `flood <n>`: as fast as it can, `n` log lines, `n` progress updates of one card and `n` texts of the status
//!   item "state" (the last ones: `flood <n-1>`, `Fault: flood <n-1>`).

use crate::api_ops;
use filemar_plugin_api::{
    Error, Host, ListColumn, ListRef, NavTarget, OperationResult, Pane, ProgressFlags, Select, SelectItems, SelectMode,
    TabAction, View,
};
use std::time::Instant;

/// What a call answered: its value and data lines.
pub type Answer = Result<(String, Vec<String>), String>;

fn err(e: Error) -> String {
    e.to_string()
}

pub fn run(host: Host) -> Result<(), String> {
    let dir = host.storage_dir();
    let request = std::fs::read_to_string(dir.join("api-request")).map_err(|e| e.to_string())?;
    let fields: Vec<&str> = request.trim_end_matches(['\r', '\n']).split('\t').collect();
    let started = Instant::now();
    let answer = call(host, &fields);
    let micros = started.elapsed().as_micros();
    let text = match answer {
        Ok((value, lines)) => {
            let mut text = format!("ok\t{value}\t{micros}\n");
            for line in lines {
                text.push_str(&line);
                text.push('\n');
            }
            text
        }
        Err(message) => format!("err\t{message}\n"),
    };
    write(&dir, "api-reply", &text);
    Ok(())
}

/// Writes `name` in `dir` whole: through a temporary file, so the self-test never reads half of it.
pub fn write(dir: &std::path::Path, name: &str, text: &str) {
    let part = dir.join(format!("{name}.part"));
    if std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(&part, dir.join(name));
    }
}

/// Writes the result of operation `id` for the self-test.
pub fn operation_ended(host: Host, id: u64, result: &OperationResult<'_>) {
    let text = match result {
        OperationResult::Done => "done".to_owned(),
        OperationResult::Failed(errors) => format!("failed\t{}", errors.replace('\n', " | ")),
        OperationResult::Cancelled => "cancelled".to_owned(),
    };
    write(&host.storage_dir(), &format!("api-op-{id}"), &text);
}

fn opt(field: Option<&&str>) -> Option<String> {
    field.filter(|f| !f.is_empty() && **f != "-").map(|f| (*f).to_owned())
}

fn call(host: Host, f: &[&str]) -> Answer {
    let arg = |i: usize| f.get(i).copied().unwrap_or("");
    let none = || Ok((String::new(), Vec::new()));
    match arg(0) {
        "op" => api_ops::operation(host, &f[1..]),
        "cancel" => {
            let id = arg(1).parse().map_err(|_| "bad id".to_owned())?;
            host.cancel_operation(filemar_plugin_api::OperationId(id)).map_err(err)?;
            none()
        }
        "undo" => host.undo(None).map_err(err).and_then(|()| none()),
        "redo" => host.redo(None).map_err(err).and_then(|()| none()),
        "trash" => {
            let items = host.trash().map_err(err)?;
            Ok((items.len().to_string(), items.iter().map(|i| format!("{}\t{}", i.id.0, i.original_path)).collect()))
        }
        "select" => select(host, f),
        "navigate-select" => {
            host.navigate(arg(1), NavTarget::Current, None).map_err(err)?;
            let paths = &f[2..];
            let request = Select { folder: Some(arg(1)), ..Select::paths(paths) };
            Ok((host.select(&request).map_err(err)?.to_string(), Vec::new()))
        }
        "navigate-tab" => host.navigate(arg(1), NavTarget::NewTab, None).map_err(err).and_then(|()| none()),
        "selection" => {
            let info = host.selection(&ListRef::ACTIVE).map_err(err)?;
            Ok((info.focused.unwrap_or_default(), info.paths))
        }
        "list" => {
            let info = host.list(&ListRef::ACTIVE).map_err(err)?;
            Ok((info.items.len().to_string(), info.items.into_iter().map(|i| i.name).collect()))
        }
        "windows" => {
            let mut lines = Vec::new();
            for w in host.windows().map_err(err)? {
                for t in w.tabs {
                    let view = t.view.map(|v| format!("{v:?}")).unwrap_or_default();
                    let (id, pinned, group_id) = (t.id, t.pinned, t.group_id);
                    lines.push(format!("{}\t{id}\t{}\t{pinned}\t{group_id}\t{}\t{view}", w.id, t.folder, t.group));
                }
            }
            Ok((lines.len().to_string(), lines))
        }
        "tab" => tab_action(host, f),
        "run" => host.run_command(None, arg(1)).map_err(err).and_then(|()| none()),
        "all" => {
            crate::places::show_all(host, arg(1));
            none()
        }
        "flood" => {
            let n: u32 = arg(1).parse().map_err(|_| "bad count".to_owned())?;
            let id = host.progress_start("Fault flood", ProgressFlags::NONE);
            for i in 0..n {
                host.info(&format!("flood {i}"));
                host.progress_update(id, Some(i as f32 / n as f32), &format!("Step {i}"));
                host.set_status_item("state", &format!("Fault: flood {i}"), "").map_err(err)?;
            }
            host.progress_end(id);
            none()
        }
        other => Err(format!("unknown call {other}")),
    }
}

fn select(host: Host, f: &[&str]) -> Answer {
    let arg = |i: usize| f.get(i).copied().unwrap_or("");
    let mode = match arg(1) {
        "add" => SelectMode::Add,
        "remove" => SelectMode::Remove,
        "toggle" => SelectMode::Toggle,
        _ => SelectMode::Replace,
    };
    let rest = f.get(5..).unwrap_or(&[]);
    let numbered: Vec<String>;
    let numbered_refs: Vec<&str>;
    let items = match arg(2) {
        // The self-test's 100k folder ("file 000000.txt", "file 000001.jpg", …, the extensions in turn), made here so
        // the self-test does not hold 100k paths itself: `numbered <folder> - <count>`.
        "numbered" => {
            const EXTENSIONS: [&str; 6] = ["txt", "jpg", "rs", "pdf", "md", "png"];
            let folder = std::path::Path::new(arg(3));
            let count = arg(5).parse::<usize>().unwrap_or(0);
            numbered = (0..count)
                .map(|i| folder.join(format!("file {i:06}.{}", EXTENSIONS[i % EXTENSIONS.len()])))
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            numbered_refs = numbered.iter().map(String::as_str).collect();
            SelectItems::Paths(&numbered_refs)
        }
        "all" => SelectItems::All,
        "none" => SelectItems::None,
        "invert" => SelectItems::Invert,
        "pattern" => SelectItems::Pattern(arg(5)),
        _ => SelectItems::Paths(rest),
    };
    let (folder, focus) = (opt(f.get(3)), opt(f.get(4)));
    let folder = if arg(2) == "numbered" { None } else { folder };
    let request = Select { list: ListRef::ACTIVE, folder: folder.as_deref(), mode, items, focus: focus.as_deref() };
    Ok((host.select(&request).map_err(err)?.to_string(), Vec::new()))
}

fn column(text: &str) -> ListColumn<'_> {
    match text {
        "modified" => ListColumn::Modified,
        "type" => ListColumn::Type,
        "size" => ListColumn::Size,
        "created" => ListColumn::Created,
        "accessed" => ListColumn::Accessed,
        "changed" => ListColumn::Changed,
        "name" => ListColumn::Name,
        other => ListColumn::Plugin(other.trim_start_matches("plugin:")),
    }
}

fn view(text: &str) -> View {
    match text {
        "list" => View::List,
        "tiles" => View::Tiles,
        "medium" => View::MediumIcons,
        "large" => View::LargeIcons,
        _ => View::Details,
    }
}

/// `tab <tab id|0> <action> <args…>`: actions `activate`, `close`, `pin`, `unpin`, `to-group <id>`, `new-group
/// <name>`, `ungroup`, `rename-group <id> <name>`, `view <details|list|tiles|medium|large>`, `sort <column> <0|1>`,
/// `group <column|->`, `filter <text>`.
fn tab_action(host: Host, f: &[&str]) -> Answer {
    let arg = |i: usize| f.get(i).copied().unwrap_or("");
    let tab: u64 = arg(1).parse().unwrap_or(0);
    let list = if tab == 0 { ListRef::ACTIVE } else { ListRef { window: "", tab, pane: Pane::Tab } };
    let group = || arg(3).parse::<u64>().unwrap_or(0);
    let action = match arg(2) {
        "activate" => TabAction::Activate,
        "close" => TabAction::Close,
        "pin" => TabAction::Pin,
        "unpin" => TabAction::Unpin,
        "to-group" => TabAction::ToGroup(group()),
        "new-group" => TabAction::NewGroup(arg(3)),
        "ungroup" => TabAction::Ungroup,
        "rename-group" => TabAction::RenameGroup { group: group(), name: arg(4) },
        "view" => TabAction::SetView(view(arg(3))),
        "sort" => TabAction::SetSort { column: column(arg(3)), descending: arg(4) == "1" },
        "group" => TabAction::SetGroupBy(opt(f.get(3)).is_some().then(|| column(arg(3)))),
        "filter" => TabAction::SetFilter(arg(3)),
        other => return Err(format!("unknown tab action {other}")),
    };
    Ok((host.tab_action(&list, &action).map_err(err)?.to_string(), Vec::new()))
}
