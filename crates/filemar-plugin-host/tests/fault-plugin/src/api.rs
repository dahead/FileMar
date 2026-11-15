//! The command `api`: filemar's self-test (`FILEMAR_BENCH_ONLY=plugins`) drives the API through it. Each run reads
//! one call from `<storage>/api-request` (fields separated by tabs) and writes `<storage>/api-reply`: a first line
//! `ok <TAB> <value> <TAB> <microseconds>` or `err <TAB> <message>`, then data lines. A file operation's result
//! arrives later as `<storage>/api-op-<id>` (`done`, `failed <TAB> <errors>` or `cancelled`).
//!
//! Calls (see `crates/filemar/src/bench/checks/plugins*.rs` for their use):
//! - `op <kind> <conflict> <select 0|1> <args…>`: a file operation ([`crate::api_ops`]), value: its job;
//! - `cancel <id>`, `undo`, `redo`, `trash` (data: `id <TAB> original path`);
//! - `select <mode> <what> <folder|-> <focus|-> <paths or pattern…>`, value: the matched count;
//! - `navigate-select <folder> <path…>`: navigate the active list, then select at once (no wait in between);
//! - `navigate-tab <path>`: navigate to `path` in a new tab (a `.fault` file opens in its own tab);
//! - `selection` (value: the focused path, data: the selected paths), `list` (value: items, data: names), `nodes`
//!   (a list that shows nodes: value: nodes, data: labels);
//! - `windows` (data: `window <TAB> tab id <TAB> folder <TAB> pinned <TAB> group id <TAB> group <TAB> view`);
//! - `tab <tab id|0> <action> <args…>` ([`tab_action`]), value: a new group's id;
//! - `run <command id>`, `all <folder>` (the root "All files" lists `folder`);
//! - `flood <n>`: as fast as it can, `n` log lines, `n` progress updates of one job and `n` texts of the status
//!   item "state" (the last ones: `flood <n-1>`, `Fault: flood <n-1>`).

use crate::api_ops;
use filemar_plugin_api::{
    Error, Host, JobResult, JobShow, ListColumn, ListRef, NavTarget, Pane, SelectIn, SelectMode, View,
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

/// Writes the result of the operation `job` for the self-test.
pub fn operation_ended(host: Host, job: u64, result: JobResult, errors: &[&str]) {
    let text = match result {
        JobResult::Done => "done".to_owned(),
        JobResult::Failed => format!("failed\t{}", errors.join(" | ")),
        JobResult::Cancelled => "cancelled".to_owned(),
    };
    write(&host.storage_dir(), &format!("api-op-{job}"), &text);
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
            host.job_cancel(id).map_err(err)?;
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
            let within = SelectIn { folder: Some(arg(1)), ..SelectIn::default() };
            Ok((host.select_items(&within, &f[2..], None).map_err(err)?.to_string(), Vec::new()))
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
        "nodes" => {
            let info = host.node_list(&ListRef::ACTIVE).map_err(err)?;
            Ok((info.nodes.len().to_string(), info.nodes.into_iter().map(|n| n.label).collect()))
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
            let job = host.job_start("Fault flood", JobShow::default()).map_err(err)?;
            for i in 0..n {
                host.info(&format!("flood {i}"));
                let _ = host.job_progress(job, Some(f64::from(i) / f64::from(n)), 0, 0, &format!("Step {i}"));
                host.set_status_item("state", &format!("Fault: flood {i}"), "").map_err(err)?;
            }
            host.job_end(job).map_err(err)?;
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
    let (folder, focus) = (opt(f.get(3)), opt(f.get(4)));
    let numbered = arg(2) == "numbered";
    let within = SelectIn { list: ListRef::ACTIVE, folder: if numbered { None } else { folder.as_deref() }, mode };
    let matched = match arg(2) {
        // The self-test's 100k folder ("file 000000.txt", "file 000001.jpg", …, the extensions in turn), made here so
        // the self-test does not hold 100k paths itself: `numbered <folder> - <count>`.
        "numbered" => {
            const EXTENSIONS: [&str; 6] = ["txt", "jpg", "rs", "pdf", "md", "png"];
            let folder = std::path::Path::new(arg(3));
            let count = arg(5).parse::<usize>().unwrap_or(0);
            let paths: Vec<String> = (0..count)
                .map(|i| folder.join(format!("file {i:06}.{}", EXTENSIONS[i % EXTENSIONS.len()])))
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
            host.select_items(&within, &paths, None)
        }
        "all" => host.select_all(&within.list),
        "none" => host.select_none(&within.list).map(|()| 0),
        "invert" => host.select_invert(&within.list),
        "pattern" => host.select_pattern(&within, arg(5)),
        _ => host.select_items(&within, rest, focus.as_deref()),
    };
    Ok((matched.map_err(err)?.to_string(), Vec::new()))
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
/// `group <column|->`, `filter <text>`; the value is a new group's id, else 0.
fn tab_action(host: Host, f: &[&str]) -> Answer {
    let arg = |i: usize| f.get(i).copied().unwrap_or("");
    let tab: u64 = arg(1).parse().unwrap_or(0);
    let list = if tab == 0 { ListRef::ACTIVE } else { ListRef { window: "", tab, pane: Pane::Tab } };
    let group = || arg(3).parse::<u64>().unwrap_or(0);
    let done = |r: Result<(), Error>| r.map(|()| 0);
    let value = match arg(2) {
        "activate" => done(host.tab_activate(&list)),
        "close" => done(host.tab_close(&list)),
        "pin" => done(host.tab_pin(&list, true)),
        "unpin" => done(host.tab_pin(&list, false)),
        "to-group" => done(host.tab_group(&list, Some(group()))),
        "new-group" => host.tab_group_new(&list, arg(3)),
        "ungroup" => done(host.tab_group(&list, None)),
        "rename-group" => done(host.group_rename(None, group(), arg(4))),
        "view" => done(host.list_set_view(&list, view(arg(3)))),
        "sort" => done(host.list_set_sort(&list, column(arg(3)), arg(4) == "1")),
        "group" => done(host.list_set_grouping(&list, opt(f.get(3)).is_some().then(|| column(arg(3))))),
        "filter" => done(host.list_set_filter(&list, arg(3))),
        other => return Err(format!("unknown tab action {other}")),
    };
    Ok((value.map_err(err)?.to_string(), Vec::new()))
}
