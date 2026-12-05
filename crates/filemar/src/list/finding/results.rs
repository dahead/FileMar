//! What the search box does with its text ([`Scope`]), and the search results a list shows instead of the folder's
//! items ([`Results`]): the hits stream in from a worker; every hit keeps its folder (the
//! "Folder" column) and, for the full-text search, its first matching line (the "Match" column).

use super::search_worker::Msg;
use crate::ops::clip::CutMark;
use filemar_fs::control::Control;
use filemar_fs::listing::{ItemIx, ItemVec, Listing};
use filemar_fs::path::Place;
use filemar_fs::search::SavedSearch;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// What the search box does with its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Scope {
    /// Filter the shown folder (live, per keystroke).
    #[default]
    Folder,
    /// Find items by name in all subfolders.
    Subfolders,
    /// Find files containing the text in all subfolders.
    Contents,
}

impl Scope {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Scope::Folder => filemar_i18n::t("common.this_folder"),
            Scope::Subfolders => filemar_i18n::t("common.subfolders"),
            Scope::Contents => filemar_i18n::t("list.file_contents"),
        }
    }
}

/// The search results shown by a list.
pub(in crate::list) struct Results {
    scope: Scope,
    query: String,
    /// The folder searched below (the shown folder, or a saved search's folder): a local folder lends the hits'
    /// paths to the system.
    root: Place,
    /// The searched folder's text form, which the hits' folders are relative to.
    root_path: PathBuf,
    /// The saved search these are the results of, as it was when the search started.
    saved: Option<Box<SavedSearch>>,
    /// The folder the running search is in.
    current: Option<PathBuf>,
    /// Folders of the hits, relative to the searched folder ("" = the folder itself).
    dirs: Vec<String>,
    /// Folder id per item.
    item_dir: ItemVec<u32>,
    /// First matching line per item ("12: text"); empty for a search by name.
    matches: ItemVec<String>,
    rx: Option<Receiver<Msg>>,
    control: Control,
    started: Instant,
    elapsed: Option<Duration>,
}

impl Drop for Results {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl Results {
    /// Results of the search in `scope` for `query` below `root` that a worker runs under `control`, sending to `rx`.
    pub(super) fn new(
        scope: Scope,
        query: &str,
        root: Place,
        saved: Option<Box<SavedSearch>>,
        rx: Receiver<Msg>,
        control: Control,
    ) -> Self {
        Results {
            scope,
            query: query.to_owned(),
            root_path: root.to_path(),
            root,
            saved,
            current: None,
            dirs: Vec::new(),
            item_dir: ItemVec::new(),
            matches: ItemVec::new(),
            rx: Some(rx),
            control,
            started: Instant::now(),
            elapsed: None,
        }
    }

    pub(in crate::list) fn scope(&self) -> Scope {
        self.scope
    }

    pub(in crate::list) fn query(&self) -> &str {
        &self.query
    }

    /// The folder searched below.
    pub(in crate::list) fn root(&self) -> &Place {
        &self.root
    }

    /// The searched folder's path, which the hits' folders are relative to.
    pub(in crate::list) fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// The saved search these are the results of, as it was when the search started.
    pub(in crate::list) fn saved(&self) -> Option<&SavedSearch> {
        self.saved.as_deref()
    }

    /// The saved search shown was renamed without new criteria: the results stay and follow its new name.
    pub(in crate::list) fn set_saved(&mut self, saved: SavedSearch) {
        self.saved = Some(Box::new(saved));
    }

    pub(in crate::list) fn is_running(&self) -> bool {
        self.rx.is_some()
    }

    /// How long the finished search took.
    pub(in crate::list) fn elapsed(&self) -> Option<Duration> {
        self.elapsed
    }

    /// Stops the running search, keeping the hits found so far.
    pub(in crate::list) fn stop(&mut self) {
        self.control.cancel();
    }

    /// The folder the running search is in, for the text beside the hit count: below the searched folder relative
    /// to it (its own name for the folder itself).
    pub(in crate::list) fn location(&self) -> Option<String> {
        let current = self.current.as_deref()?;
        let shown = match current.strip_prefix(&self.root_path) {
            Ok(rel) if !rel.as_os_str().is_empty() => rel.to_string_lossy(),
            _ => filemar_ui_base::format::path_title(current),
        };
        Some(shown.into_owned())
    }

    /// The folder of hit `i`, relative to the searched folder ("" = the folder itself).
    pub(in crate::list) fn folder_of(&self, i: ItemIx) -> &str {
        &self.dirs[self.item_dir[i] as usize]
    }

    /// The first matching line of hit `i` ("" for a search by name).
    pub(in crate::list) fn match_of(&self, i: ItemIx) -> &str {
        self.matches.get(i).map_or("", String::as_str)
    }

    /// What the bars show of the results, for the list's chrome stamp.
    pub(super) fn stamp(&self) -> (bool, Option<Duration>, usize, &Option<PathBuf>) {
        (self.is_running(), self.elapsed, self.dirs.len(), &self.current)
    }

    /// Takes the worker's messages since the last call, handing each batch's hits to `append` (which adds them to
    /// the list's items); returns whether anything changed.
    pub(in crate::list) fn receive(&mut self, mut append: impl FnMut(Listing)) -> bool {
        let Some(rx) = &self.rx else { return false };
        let mut changed = false;
        loop {
            match rx.try_recv() {
                Ok(Msg::Hits(batch)) => {
                    let batch = *batch;
                    append(batch.listing);
                    self.dirs.extend(batch.new_dirs);
                    self.item_dir.append(batch.item_dir);
                    self.matches.append(batch.matches);
                    changed = true;
                }
                Ok(Msg::Folder(folder)) => {
                    self.current = Some(folder);
                    changed = true;
                }
                Ok(Msg::Done) | Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.current = None;
                    self.elapsed = Some(self.started.elapsed());
                    changed = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        changed
    }

    /// Hit `from` was renamed to the new item just added: the new one gets its folder and matching line.
    pub(in crate::list) fn copy_hit(&mut self, from: ItemIx) {
        let dir = self.item_dir[from];
        self.item_dir.push(dir);
        if let Some(line) = self.matches.get(from).cloned() {
            self.matches.push(line);
        }
    }

    /// Per hit folder, whether it is in or below one of the `changed` folders.
    pub(in crate::list) fn touched(&self, changed: &[PathBuf]) -> Vec<bool> {
        let case = filemar_platform::current().path_case();
        self.dirs
            .iter()
            .map(|d| {
                // The searched folder is `root`, not the shown folder (a saved search's tab shows `::Search:<id>`).
                let folder = if d.is_empty() { self.root_path.clone() } else { self.root_path.join(d) };
                changed.iter().any(|c| case.is_under(&folder, c))
            })
            .collect()
    }

    /// Whether hit `i`'s folder is one of the [`Self::touched`] ones.
    pub(in crate::list) fn in_touched(&self, touched: &[bool], i: ItemIx) -> bool {
        touched.get(self.item_dir[i] as usize).copied().unwrap_or(false)
    }

    /// The hit folder that is the cut items' folder.
    pub(in crate::list) fn cut_dir(&self, cut: &CutMark) -> Option<usize> {
        let case = filemar_platform::current().path_case();
        let (cut_key, folder_key) = (case.path_key(&cut.folder), case.path_key(&self.root_path));
        let Ok(rel) = cut_key.as_path().strip_prefix(folder_key.as_path()) else { return None };
        let rel = case.path_key(rel);
        self.dirs.iter().position(|d| case.path_key(Path::new(d)) == rel)
    }

    /// Whether hit `i` lies in hit folder `dir`.
    pub(in crate::list) fn in_dir(&self, i: ItemIx, dir: usize) -> bool {
        self.item_dir[i] as usize == dir
    }
}
