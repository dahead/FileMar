//! "Compare the two lists" (View menu): per window, the folder of the active tab is compared with the folder of the
//! second list, on the plugin's own thread. Both folders get folder data – a mark per item that differs (a tinted
//! row and the "Compare" column) and the totals in the status bar – which follows when either list shows another
//! folder, the tab changes or items change. Closing the second list ends comparing in that window.
//! "Select differences" (Edit menu) selects what the other side lacks or has older.

use crate::folders::{self, Counts, Entry, Mark};
use crate::texts::{number, text};
use filemar_plugin_api::{Host, ListRef, SelectIn, SelectMode, WindowInfo};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;

/// filemar's command that shows and hides the second list.
const SECOND_LIST: &str = "SecondList";

#[derive(Default)]
struct Shared {
    /// Windows (ids) that compare their two lists.
    on: Mutex<HashSet<String>>,
    /// Per compared folder the names of its items that differ ("Select differences").
    differences: Mutex<HashMap<String, Vec<String>>>,
    stop: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The plugin's side: asks the thread to compare again. Dropping it stops and joins the thread.
pub struct Lists {
    host: Host,
    shared: Arc<Shared>,
    /// A folder that changed or is shown now; `None`: compare again in any case.
    tx: Option<mpsc::Sender<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl Lists {
    pub fn start(host: Host) -> Result<Lists, String> {
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let worker = Worker { host, shared: shared.clone(), rx, pairs: Vec::new(), sent: HashSet::new() };
        let thread = std::thread::Builder::new()
            .name("compare".into())
            .spawn(move || worker.run())
            .map_err(|e| e.to_string())?;
        Ok(Lists { host, shared, tx: Some(tx), thread: Some(thread) })
    }

    /// Whether any window compares (else folder events need no work).
    pub fn comparing(&self) -> bool {
        !lock(&self.shared.on).is_empty()
    }

    /// `folder` changed or is shown now (`None`: compare again in any case).
    pub fn changed(&self, folder: Option<String>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(folder);
        }
    }

    /// Turns comparing on in the window the user works in – opening its second list if needed – or off.
    pub fn toggle(&self) -> Result<(), String> {
        let windows = self.host.windows().map_err(|e| format!("cannot read the windows: {e}"))?;
        let Some(window) = windows.iter().find(|w| w.focused).or(windows.first()) else { return Ok(()) };
        if lock(&self.shared.on).remove(&window.id) {
            self.changed(None);
            return Ok(());
        }
        if window.second_folder.is_none() {
            self.host
                .run_command(Some(&window.id), SECOND_LIST)
                .map_err(|e| format!("cannot show the second list: {e}"))?;
        }
        lock(&self.shared.on).insert(window.id.clone());
        self.changed(None);
        Ok(())
    }

    /// Selects the items of the active list's `folder` that differ from the other list's.
    pub fn select_differences(&self, folder: &str) {
        let host = &self.host;
        let names = lock(&self.shared.differences).get(folder).cloned();
        let Some(names) = names else {
            host.show_status(&text(host, "Turn on “Compare the two lists” first.", &[]), true);
            return;
        };
        let paths: Vec<String> =
            names.iter().map(|n| Path::new(folder).join(n).to_string_lossy().into_owned()).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let within = SelectIn { list: ListRef::ACTIVE, folder: Some(folder), mode: SelectMode::Replace };
        let selected = match paths.is_empty() {
            true => host.select_none(&within.list).map(|()| 0),
            false => host.select_items(&within, &paths, None),
        };
        if let Err(e) = selected {
            host.warn(&format!("cannot select the differences: {e}"));
        }
    }
}

impl Drop for Lists {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The folders to compare: per window that compares, its active tab's folder and its second list's folder. Windows
/// that are gone or show no second list stop comparing.
fn pairs(windows: &[WindowInfo], on: &mut HashSet<String>) -> Vec<(String, String)> {
    on.retain(|id| windows.iter().any(|w| w.id == *id && w.second_folder.is_some()));
    windows
        .iter()
        .filter(|w| on.contains(&w.id))
        .filter_map(|w| {
            let tab = w.tabs.iter().find(|t| t.active)?;
            Some((tab.folder.clone(), w.second_folder.clone()?))
        })
        .collect()
}

/// "Compare: 2 only here · 1 newer", or "Compare: same contents".
fn status(host: &Host, c: Counts) -> String {
    let parts =
        [(c.only_here, "{} only here"), (c.newer, "{} newer"), (c.older, "{} older"), (c.different, "{} different")];
    let shown: Vec<String> =
        parts.iter().filter(|(n, _)| *n > 0).map(|&(n, t)| text(host, t, &[&number(host, n as u64)])).collect();
    if shown.is_empty() {
        text(host, "Compare: same contents", &[])
    } else {
        text(host, "Compare: {}", &[&shown.join(" · ")])
    }
}

struct Worker {
    host: Host,
    shared: Arc<Shared>,
    rx: mpsc::Receiver<Option<String>>,
    /// The folders compared last.
    pairs: Vec<(String, String)>,
    /// Folders filemar has data of this plugin for.
    sent: HashSet<String>,
}

impl Worker {
    fn run(mut self) {
        while let Ok(first) = self.rx.recv() {
            // Requests that piled up meanwhile are answered by one comparison.
            let mut changed = vec![first];
            changed.extend(self.rx.try_iter());
            if self.shared.stop.load(Ordering::Relaxed) {
                return;
            }
            self.update(&changed);
        }
    }

    fn update(&mut self, changed: &[Option<String>]) {
        let Ok(windows) = self.host.windows() else { return };
        let pairs = pairs(&windows, &mut lock(&self.shared.on));
        let new_pairs = pairs != self.pairs;
        let touched = |f: &str| pairs.iter().any(|(a, b)| a == f || b == f);
        if !new_pairs && !changed.iter().any(|c| c.as_deref().is_none_or(touched)) {
            return;
        }
        let mut sent = HashSet::new();
        let mut differences = HashMap::new();
        for (a, b) in &pairs {
            let (Ok(items_a), Ok(items_b)) = (folders::read(Path::new(a)), folders::read(Path::new(b))) else {
                if new_pairs {
                    let msg = text(&self.host, "The two lists can be compared in folders only.", &[]);
                    self.host.show_status(&msg, true);
                }
                continue;
            };
            let (marks_a, marks_b) = folders::compare(&items_a, &items_b, cfg!(windows));
            for (folder, items, marks) in [(a, &items_a, &marks_a), (b, &items_b, &marks_b)] {
                self.send(folder, items, marks);
                let differ = items.iter().zip(marks).filter(|(_, m)| m.differs()).map(|(e, _)| e.name.clone());
                differences.insert(folder.clone(), differ.collect::<Vec<_>>());
                sent.insert(folder.clone());
            }
        }
        for gone in self.sent.difference(&sent) {
            let _ = self.host.clear_folder_data(Some(gone));
        }
        self.sent = sent;
        self.pairs = pairs;
        *lock(&self.shared.differences) = differences;
    }

    fn send(&self, folder: &str, items: &[Entry], marks: &[Mark]) {
        // filemar names an item by its full path.
        let base = Path::new(folder);
        let marked: Vec<(String, &str)> = items
            .iter()
            .zip(marks)
            .filter_map(|(e, m)| Some((base.join(&e.name).to_string_lossy().into_owned(), m.id()?)))
            .collect();
        let marked: Vec<(&str, &str)> = marked.iter().map(|(path, id)| (path.as_str(), *id)).collect();
        let status = status(&self.host, folders::counts(marks));
        let sent =
            self.host.set_item_marks(folder, &marked).and_then(|()| self.host.set_folder_status(folder, &status));
        if let Err(e) = sent {
            self.host.warn(&format!("cannot hand over the marks of {folder}: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::TabInfo;

    fn window(id: &str, tab: &str, second: Option<&str>) -> WindowInfo {
        let tabs = vec![
            TabInfo { id: 1, folder: "/other".into(), ..TabInfo::default() },
            TabInfo { id: 2, folder: tab.into(), active: true, ..TabInfo::default() },
        ];
        WindowInfo { id: id.into(), tabs, second_folder: second.map(Into::into), ..WindowInfo::default() }
    }

    #[test]
    fn compares_the_active_tab_with_the_second_list_where_turned_on() {
        let windows = [window("w1", "/a", Some("/b")), window("w2", "/c", Some("/d")), window("w3", "/e", None)];
        let mut on: HashSet<String> = ["w1", "w3", "gone"].map(String::from).into();
        assert_eq!(pairs(&windows, &mut on), [("/a".to_owned(), "/b".to_owned())]);
        // A window without its second list, or gone, stops comparing.
        assert_eq!(on, ["w1".to_owned()].into());
    }
}
