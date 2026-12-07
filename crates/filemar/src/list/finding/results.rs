//! The search results a list shows instead of the folder's items ([`Results`]): the hits stream in from a worker;
//! every hit keeps its folder (the "Folder" column) and, for the full-text search, its first matching line (the
//! "Match" column).

use super::Scope;
use super::search_worker::Msg;
use crate::ops::clip::CutItems;
use filemar_fs::control::Control;
use filemar_fs::listing::{ItemIx, ItemVec, Listing};
use filemar_fs::path::Place;
use filemar_fs::search::{LineMatch, SavedSearch, Unreadable};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// A hit folder's id: its place in the order the folders were first seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::list) struct HitDir(u32);

impl HitDir {
    /// The id of the `n`th folder seen.
    pub(super) fn nth(n: usize) -> HitDir {
        HitDir(u32::try_from(n).unwrap_or(u32::MAX))
    }

    fn index(self) -> usize {
        self.0 as usize
    }
}

/// The folder of hits, relative to the searched folder (empty: the searched folder itself).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::list) struct HitFolder(PathBuf);

impl HitFolder {
    /// The folder at `rel` below the searched one.
    pub(super) fn new(rel: &Path) -> HitFolder {
        HitFolder(rel.to_path_buf())
    }

    /// Whether this is the searched folder itself.
    pub(in crate::list) fn is_root(&self) -> bool {
        self.0.as_os_str().is_empty()
    }

    /// The folder relative to the searched one.
    pub(in crate::list) fn path(&self) -> &Path {
        &self.0
    }
}

/// Per hit folder, whether a change touched it ([`Results::touched`]).
pub(in crate::list) struct TouchedDirs(Vec<bool>);

impl TouchedDirs {
    pub(in crate::list) fn has(&self, dir: HitDir) -> bool {
        self.0.get(dir.index()).copied().unwrap_or(false)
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
    /// Folders of the hits, in [`HitDir`] order.
    dirs: Vec<HitFolder>,
    /// Folder per item.
    item_dir: ItemVec<HitDir>,
    /// First matching line per item; empty for a search by name.
    matches: ItemVec<LineMatch>,
    /// The folders the search could not read so far.
    unreadable: Unreadable,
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
            unreadable: Unreadable::default(),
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

    /// The folder of hit `i`.
    pub(in crate::list) fn folder_of(&self, i: ItemIx) -> &HitFolder {
        &self.dirs[self.dir_of(i).index()]
    }

    /// The id of hit `i`'s folder.
    pub(in crate::list) fn dir_of(&self, i: ItemIx) -> HitDir {
        self.item_dir[i]
    }

    /// The first matching line of hit `i` (`None` for a search by name).
    pub(in crate::list) fn match_of(&self, i: ItemIx) -> Option<&LineMatch> {
        self.matches.get(i)
    }

    /// The folders the search could not read (known when it ends).
    pub(in crate::list) fn unreadable(&self) -> Unreadable {
        self.unreadable
    }

    /// What the bars show of the results, for the list's chrome stamp.
    pub(super) fn stamp(&self) -> (bool, Option<Duration>, usize, u64, &Option<PathBuf>) {
        (self.is_running(), self.elapsed, self.dirs.len(), self.unreadable.folders, &self.current)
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
                Ok(Msg::Done(unreadable)) => {
                    self.unreadable = unreadable;
                    self.finish();
                    changed = true;
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.finish();
                    changed = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        changed
    }

    /// The search ended: no more messages.
    fn finish(&mut self) {
        self.rx = None;
        self.current = None;
        self.elapsed = Some(self.started.elapsed());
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
    pub(in crate::list) fn touched(&self, changed: &[PathBuf]) -> TouchedDirs {
        let case = filemar_platform::current().path_case();
        // The searched folder is `root`, not the shown folder (a saved search's tab shows `::Search:<id>`).
        let touched = |d: &HitFolder| {
            let folder = if d.is_root() { self.root_path.clone() } else { self.root_path.join(d.path()) };
            changed.iter().any(|c| case.is_under(&folder, c))
        };
        TouchedDirs(self.dirs.iter().map(touched).collect())
    }

    /// The hit folder that is the cut items' folder.
    pub(in crate::list) fn cut_dir(&self, cut: &CutItems) -> Option<HitDir> {
        let case = filemar_platform::current().path_case();
        let (cut_key, folder_key) = (case.path_key(&cut.folder), case.path_key(&self.root_path));
        let rel = cut_key.as_path().strip_prefix(folder_key.as_path()).ok()?;
        let at = self.dirs.iter().position(|d| case.path_key(d.path()).as_path() == rel)?;
        Some(HitDir::nth(at))
    }
}
