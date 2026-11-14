//! 26.6: the calls that took the place of the structs with several purposes. The command `recut` works on the
//! real folder of the focused list and writes what each call answered to `recut.txt` in the storage folder: the
//! three parts of the folder's data (a mark, the values of a field, the status text), every way of selecting, the
//! list and tab calls, and a file operation whose end comes as an event. `recut-work` starts work of the plugin's
//! own as a job, `recut-end` ends it. `recut-nodes` reads the focused list as nodes. A navigation pane section
//! shows the children of the root `memfs://`, and a context menu entry is for its files.

use filemar_plugin_api::{
    Address, Command, Error, Event, Field, FieldKind, FileOperation, Host, Invocation, JobShow, ListColumn, ListRef,
    Mark, MenuEntry, MenuPlace, OperationOptions, SelectIn, SelectMode, Value,
};
use std::sync::atomic::{AtomicU64, Ordering};

/// The file the answers go to, one `name=value` line each.
pub const REPORT: &str = "recut.txt";
/// The field whose values the items of a real folder get.
pub const SIZE: &str = "recut-size";
const STATE: &str = "recut-state";
const MARK: &str = "recut-mark";

/// The job of the plugin's own work and of its file operation.
static WORK: AtomicU64 = AtomicU64::new(0);
static OPERATION: AtomicU64 = AtomicU64::new(0);

pub fn register(host: &Host) -> Result<(), Error> {
    for id in ["recut", "recut-work", "recut-end", "recut-nodes", "recut-menu"] {
        host.register_command(&Command { id, title: id, ..Command::default() })?;
    }
    host.register_field(&Field { id: SIZE, title: "Recut size", kind: FieldKind::Size, ..Field::default() })?;
    host.register_field(&Field { id: STATE, title: "Recut state", ..Field::default() })?;
    host.register_mark(&Mark { id: MARK, column: STATE, text: "R", label: "Recut", ..Mark::default() })?;
    let entry = MenuEntry { id: "recut-for-files", command: "recut-menu", ..MenuEntry::default() };
    host.register_menu_entry(&entry, MenuPlace::Nodes(&[filemar_plugin_api::files::FILE]))?;
    host.register_node_section("recut-section", "VFS nodes", &Address::root(crate::fs::ROOT))
}

fn report(host: &Host, line: &str) {
    use std::io::Write as _;
    let file = std::fs::OpenOptions::new().create(true).append(true).open(host.storage_dir().join(REPORT));
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{line}");
    }
}

fn outcome<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Ok(value) => format!("{value:?}"),
        Err(e) => format!("error {}", e.0.0),
    }
}

/// Every call on the folder `folder`, which holds `a.txt`, `b.txt` and `c.md`.
fn all(host: &Host, folder: &str) {
    let item = |name: &str| format!("{folder}/{name}");
    let (a, b) = (item("a.txt"), item("b.txt"));
    let list = ListRef::ACTIVE;
    let say = |name: &str, value: String| report(host, &format!("{name}={value}"));
    say("marks", outcome(host.set_item_marks(folder, &[(&a, MARK)])));
    let values = [(a.as_str(), Value::Number(1536)), (b.as_str(), Value::Number(10))];
    say("values", outcome(host.set_item_values(folder, SIZE, &values)));
    say("status", outcome(host.set_folder_status(folder, "recut status")));
    let within = SelectIn { list, folder: Some(folder), mode: SelectMode::Replace };
    say("pattern", outcome(host.select_pattern(&within, "*.txt")));
    say("invert", outcome(host.select_invert(&list)));
    say("all", outcome(host.select_all(&list)));
    say("none", outcome(host.select_none(&list)));
    say("items", outcome(host.select_items(&within, &[&b, &item("missing")], Some(&b))));
    say("elsewhere", outcome(host.select_items(&SelectIn { folder: Some("/nowhere"), ..within }, &[&a], None)));
    say("sort", outcome(host.list_set_sort(&list, ListColumn::Name, true)));
    say("filter", outcome(host.list_set_filter(&list, "")));
    let group = host.tab_group_new(&list, "Recut");
    say("group", outcome(group.map(|id| id != 0)));
    if let Ok(group) = group {
        say("rename", outcome(host.group_rename(None, group, "Recut 2")));
        say("ungroup", outcome(host.tab_group(&list, None)));
    }
    say("pin", outcome(host.tab_pin(&list, true).and_then(|()| host.tab_pin(&list, false))));
    let created = host.operation(&FileOperation::NewFolder { path: &item("made") }, &OperationOptions::default());
    OPERATION.store(created.unwrap_or(0), Ordering::Relaxed);
    say("operation", outcome(created.map(|job| job != 0)));
    say("done", "true".to_owned());
}

fn nodes(host: &Host) {
    let say = |name: &str, value: String| report(host, &format!("{name}={value}"));
    match host.node_list(&ListRef::ACTIVE) {
        Ok(list) => {
            let first = list.nodes.first().map(|n| (n.id.clone(), n.node_type.clone(), n.values.len()));
            say("nodes", format!("{} {} {} {first:?}", list.plugin, list.nodes.len(), list.fields.join(",")));
        }
        Err(e) => say("nodes", format!("error {}", e.0.0)),
    }
    // A list of nodes is no list of files.
    say("files", outcome(host.list(&ListRef::ACTIVE).map(|l| l.items.len())));
}

pub fn invoke(host: &Host, invocation: &Invocation<'_>) -> bool {
    match invocation.command() {
        "recut" => all(host, invocation.folder()),
        "recut-work" => {
            let job = host.job_start("Recut work", JobShow { cancellable: true, status_bar: false });
            WORK.store(job.unwrap_or(0), Ordering::Relaxed);
            let progress = job.and_then(|job| host.job_progress(job, Some(0.5), 0, 0, "half"));
            report(host, &format!("work={}", outcome(progress)));
        }
        "recut-end" => report(host, &format!("end={}", outcome(host.job_end(WORK.load(Ordering::Relaxed))))),
        "recut-nodes" => nodes(host),
        "recut-menu" => report(host, &format!("menu={}", invocation.selection().count())),
        _ => return false,
    }
    true
}

/// The events of the plugin's own jobs; false: not one of them.
pub fn event(host: &Host, event: &Event<'_>) -> bool {
    match event {
        Event::JobEnded { job, result, errors } if *job == OPERATION.load(Ordering::Relaxed) => {
            report(host, &format!("ended={result:?} {}", errors.len()));
        }
        Event::JobCancelled { job } if *job == WORK.load(Ordering::Relaxed) => {
            report(host, &format!("cancelled={}", outcome(host.job_end(*job))));
        }
        _ => return false,
    }
    true
}
