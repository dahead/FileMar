//! A search on its own thread: the progress in the status bar (cancellable), the result stored, the virtual folder
//! shown – its tab activated when one shows it, else in a new tab – and the status bar saying what was found.

use crate::saved::Saved;
use crate::scan::{self, Cancelled, Stage};
use crate::shared::Shared;
use filemar_plugin_api::{ListRef, NavTarget, Pane, ProgressFlags, TabAction};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Time between two progress updates.
const UPDATE: Duration = Duration::from_millis(100);
/// Share of the bar the checksums take; the byte comparison the rest.
const CHECKSUMS: f32 = 0.95;

/// Starts a search of `roots` unless one runs.
pub fn start(shared: &Arc<Shared>, roots: Vec<String>) -> Option<JoinHandle<()>> {
    if shared.running.swap(true, Ordering::AcqRel) {
        shared.host.show_status(&shared.text("A search for duplicates is running already.", &[]), true);
        return None;
    }
    let s = shared.clone();
    let spawned = std::thread::Builder::new().name("dupes".into()).spawn(move || {
        run(&s, roots);
        s.running.store(false, Ordering::Release);
    });
    match spawned {
        Ok(thread) => Some(thread),
        Err(e) => {
            shared.running.store(false, Ordering::Release);
            shared.host.error(&format!("cannot start the search: {e}"));
            None
        }
    }
}

/// Chunks compared differ from search to search.
fn seed() -> u64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    nanos ^ (u64::from(std::process::id()) << 32)
}

fn describe(shared: &Shared, stage: Stage) -> (Option<f32>, String) {
    match stage {
        Stage::Reading { files } => {
            (None, shared.count(files, "Reading folders: 1 file", "Reading folders: {} files", &[]))
        }
        Stage::Comparing { done, total } => {
            let fraction = if total == 0 { 0.0 } else { done as f32 / total as f32 };
            let (done, total) = (shared.size(done), shared.size(total));
            (Some(CHECKSUMS * fraction), shared.text("Comparing contents: {} of {}", &[&done, &total]))
        }
        Stage::Verifying { done, total } => {
            let fraction = if total == 0 { 1.0 } else { done as f32 / total as f32 };
            let (n, total) = ((done + 1).min(total).to_string(), total.to_string());
            let text = shared.text("Comparing bytes: group {} of {}", &[&n, &total]);
            (Some(CHECKSUMS + (1.0 - CHECKSUMS) * fraction), text)
        }
    }
}

fn run(shared: &Shared, roots: Vec<String>) {
    let host = &shared.host;
    let progress = host.progress_start(
        &shared.text("Finding duplicates", &[]),
        ProgressFlags::CANCELLABLE | ProgressFlags::STATUS_BAR,
    );
    let mut last: Option<Instant> = None;
    let found = scan::find(&roots, &shared.options(), seed(), &mut |stage| {
        if shared.stop.load(Ordering::Relaxed) || host.progress_cancelled(progress) {
            return false;
        }
        if last.is_none_or(|t| t.elapsed() >= UPDATE) {
            last = Some(Instant::now());
            let (fraction, text) = describe(shared, stage);
            host.progress_update(progress, fraction, &text);
        }
        true
    });
    host.progress_end(progress);
    match found {
        Err(Cancelled) if shared.stop.load(Ordering::Relaxed) => {}
        Err(Cancelled) => host.show_status(&shared.text("The search for duplicates was cancelled.", &[]), false),
        Ok(outcome) => finish(shared, Saved::new(roots, outcome)),
    }
}

fn finish(shared: &Shared, saved: Saved) {
    shared.store(&saved);
    let mut text = if saved.groups.is_empty() {
        shared.count(saved.files, "No duplicates among 1 file", "No duplicates among {} files", &[])
    } else {
        let groups = shared.count(saved.groups.len(), "1 group of duplicates", "{} groups of duplicates", &[]);
        let files = shared.count(saved.files, "1 file", "{} files", &[]);
        let freed = shared.size(saved.wasted());
        shared.text("Found {} among {}; {} can be freed", &[&groups, &files, &freed])
    };
    if saved.unreadable > 0 {
        let unreadable = shared.count(saved.unreadable, "1 item could not be read", "{} items could not be read", &[]);
        text = format!("{text} · {unreadable}");
    }
    let found = !saved.groups.is_empty();
    *shared.saved() = Some(saved);
    show(shared, found);
    shared.host.show_status(&text, false);
}

/// Shows the result: lists showing it read it again and its first tab becomes active; with `found` and no list
/// showing it, it opens in a new tab.
fn show(shared: &Shared, found: bool) {
    let host = &shared.host;
    let folder = shared.folder();
    let windows = host.windows().unwrap_or_default();
    let shown = windows.iter().find_map(|w| w.tabs.iter().find(|t| t.folder == folder).map(|t| (w, t)));
    let showing = shown.is_some() || windows.iter().any(|w| w.second_folder.as_deref() == Some(folder.as_str()));
    if showing {
        let _ = host.refresh(Some(&folder));
    }
    match shown {
        Some((window, tab)) => {
            let list = ListRef { window: &window.id, tab: tab.id, pane: Pane::Tab };
            let _ = host.tab_action(&list, &TabAction::Activate);
        }
        None if found && !showing => {
            if let Err(e) = host.navigate(&folder, NavTarget::NewTab, None) {
                host.warn(&format!("cannot show the result: {e}"));
            }
        }
        None => {}
    }
}
