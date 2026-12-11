//! The columns the view reads itself: one per folder on the way to the shown folder ([`Sides`], kept fitting the
//! tab's folder in each paint). Each ([`SideColumn`]) is read on a worker of its own through the system's folder
//! reader and sorted by the list's rules; a reading the column no longer waits for (another folder, other rules) is
//! cancelled and its result dropped. Places that are no folder on this computer (an archive, a server, This PC, the
//! trash, a tag, search results) have no side columns.

use crate::model::{ColumnChain, ColumnId, ColumnRole, ListingRules, ReadFailure, SideListing, SideState, read_side};
use filemar_core::navigation::FavoriteTarget;
use filemar_fs::listing::Hidden;
use filemar_fs::path::LocalPath;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::theme::metrics as m;
use filemar_view::core::ListCore;
use filemar_view::scan_job::{Feed, OfRun, ScanJob};
use filemar_view::scroll::ScrollState;
use filemar_view::view_cx::ViewMut;
use gpui::App;
use std::ffi::OsString;
use std::sync::Arc;

/// What a reading sends back: the folder read and its items, or why there are none.
pub(crate) struct ColumnRead {
    folder: LocalPath,
    result: Result<SideListing, ReadFailure>,
}

/// A reading's message: its result with the run it was started in.
pub(crate) type ReadMsg = OfRun<ColumnRead>;

/// A column the view reads itself.
pub(crate) struct SideColumn {
    pub(crate) folder: LocalPath,
    pub(crate) role: ColumnRole,
    pub(crate) state: SideState,
    /// The position of the item the way leads through among the shown ones, if it is shown.
    pub(crate) marked: Option<usize>,
    pub(crate) scroll: ScrollState,
    /// The marked row is brought into view at the next paint that shows items.
    pub(crate) reveal: bool,
    /// The column without the hairline at its right edge, in window coordinates, and the height of its rows, in
    /// the last paint.
    pub(crate) body: Rect,
    pub(crate) row_h: f32,
    /// The reading of the folder, and the rules it reads (or last read) by.
    job: ScanJob<ListingRules>,
}

/// An item of a side column the pointer met.
pub(crate) struct SideItem {
    pub(crate) name: OsString,
    pub(crate) path: LocalPath,
    pub(crate) is_dir: bool,
}

impl SideColumn {
    fn new(folder: LocalPath, role: ColumnRole) -> SideColumn {
        SideColumn {
            folder,
            role,
            state: SideState::Loading,
            marked: None,
            scroll: ScrollState::default(),
            reveal: true,
            body: Rect::default(),
            row_h: m::LIST_ROW_HEIGHT,
            job: ScanJob::default(),
        }
    }

    /// The row under window point `p`, not on the scroll bar.
    pub(crate) fn row_at(&self, p: V2) -> Option<usize> {
        let SideState::Ready(side) = &self.state else { return None };
        if !self.body.contains(p) || self.scroll.on_bar(p) {
            return None;
        }
        let x = p.x - self.body.left();
        if x < m::LIST_MARGIN || x > self.body.width() - m::LIST_MARGIN {
            return None;
        }
        let at = ((p.y - self.body.top() - m::LIST_MARGIN + self.scroll.offset.y) / self.row_h).floor();
        (at >= 0.0 && (at as usize) < side.shown().len()).then_some(at as usize)
    }

    /// The item shown in row `row`.
    pub(crate) fn item(&self, row: usize) -> Option<SideItem> {
        let SideState::Ready(side) = &self.state else { return None };
        let (listing, &item) = (side.listing(), side.shown().get(row)?);
        let name = listing.os_name(item).to_os_string();
        Some(SideItem { path: self.folder.join(&name), name, is_dir: listing.item(item).is_dir() })
    }

    /// The column is for `role` from now on: another marked row comes into view.
    fn set_role(&mut self, role: ColumnRole) {
        if self.role != role {
            self.role = role;
            self.reveal = true;
            self.mark();
        }
    }

    /// Finds the marked row again (the role or the items changed).
    fn mark(&mut self) {
        self.marked = match (&self.role, &self.state) {
            (ColumnRole::Ancestor { child }, SideState::Ready(side)) => side.position(child),
            (ColumnRole::Ancestor { .. }, SideState::Loading | SideState::Failed(_)) => None,
        };
    }

    /// Reads the folder by `rules` on a worker; what the column shows stays until the reading arrives.
    fn read(&mut self, vcx: &ViewMut<'_>, rules: ListingRules) {
        self.job.restart();
        self.job.set_source(Some(rules));
        let (run, control) = self.job.start();
        let (send, reader, columns) = (vcx.core.view_sender(crate::ID), vcx.host().dir_reader(), vcx.host().columns());
        let folder = self.folder.clone();
        let (failed, unread) = (send.clone(), folder.clone());
        let started = filemar_ui_base::worker::spawn("columns-read", move || {
            let result = read_side(&folder, reader.as_ref(), &control, rules, columns);
            if control.is_cancelled() {
                return;
            }
            let result = result.map_err(|error| ReadFailure::from(&error));
            send.send(OfRun { run, msg: ColumnRead { folder, result } });
        });
        // The column shows why it stays empty instead of reading for ever.
        if !started {
            failed.send(OfRun { run, msg: ColumnRead { folder: unread, result: Err(ReadFailure::Other) } });
        }
    }

    /// Takes the reading `read` if it is the one the column waits for; returns whether it was.
    fn take(&mut self, read: ReadMsg) -> bool {
        if self.folder != read.msg.folder || self.job.run() != read.run || !self.job.running() {
            return false;
        }
        self.job.finish();
        self.state = match read.msg.result {
            Ok(side) => SideState::Ready(Arc::new(side)),
            Err(failure) => SideState::Failed(failure),
        };
        self.mark();
        true
    }
}

/// The rules the list's own items are shown by.
fn rules_of(core: &ListCore) -> ListingRules {
    let shown = core.shown();
    ListingRules { sort: shown.sort(), folders: shown.folders(), hidden: Hidden::from_show_hidden(shown.show_hidden()) }
}

#[derive(Default)]
pub(crate) struct Sides {
    /// The folder the columns lead to and how many places could have started the chain when they were made
    /// (`None`: the tab shows no folder on this computer).
    made_for: Option<(LocalPath, usize)>,
    /// The folders on the way to the shown folder, from the chain's start.
    ancestors: Vec<SideColumn>,
}

impl Sides {
    /// Whether the tab shows a folder on this computer: only then there are side columns.
    pub(crate) fn local(&self) -> bool {
        self.made_for.is_some()
    }

    pub(crate) fn ancestors_mut(&mut self) -> &mut [SideColumn] {
        &mut self.ancestors
    }

    /// The shown folder's column: the one after the folders on the way.
    pub(crate) fn active(&self) -> ColumnId {
        ColumnId::new(self.ancestors.len())
    }

    /// The side column at `id` (`None`: the shown folder's column, or none).
    pub(crate) fn column(&self, id: ColumnId) -> Option<&SideColumn> {
        self.ancestors.get(id.position())
    }

    pub(crate) fn column_mut(&mut self, id: ColumnId) -> Option<&mut SideColumn> {
        self.ancestors.get_mut(id.position())
    }

    /// The places that may start the chain changed (the favorites): the chain is made anew at the next paint.
    pub(crate) fn settings_changed(&mut self) {
        if let Some((_, starts)) = &mut self.made_for {
            *starts = usize::MAX;
        }
    }

    /// Keeps the columns fitting the tab's folder and the list's rules (each paint): another folder makes the
    /// chain anew, keeping the columns of the folders still on the way; other rules read every column again.
    /// Returns whether the chain was made anew.
    pub(crate) fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &App) -> bool {
        let folder = (vcx.feed() == Feed::Disk).then(|| vcx.core.local_folder().cloned()).flatten();
        let Some(folder) = folder else {
            self.ancestors.clear();
            return self.made_for.take().is_some();
        };
        let host = vcx.host();
        let (locations, favorites) = (host.locations(cx), &host.prefs(cx).favorites);
        let starts = locations.len() + favorites.len();
        let anew = !self.made_for.as_ref().is_some_and(|(made, n)| *made == folder && *n == starts);
        if anew {
            // The navigation pane's places: the locations, and the favorites that are folders on this computer.
            let pinned = favorites.iter().filter_map(|favorite| match favorite.target() {
                FavoriteTarget::Folder(place) => place.local_folder(),
                FavoriteTarget::File(_) => None,
            });
            let chain = ColumnChain::to(&folder, locations.iter().map(|l| &l.path).chain(pinned), host.path_case());
            let mut old = std::mem::take(&mut self.ancestors);
            for link in chain.links() {
                let role = ColumnRole::Ancestor { child: link.child.clone() };
                let kept = old.iter().position(|c| c.folder == link.folder).map(|at| old.swap_remove(at));
                let column = match kept {
                    Some(mut column) => {
                        column.set_role(role);
                        column
                    }
                    None => SideColumn::new(link.folder.clone(), role),
                };
                self.ancestors.push(column);
            }
            self.made_for = Some((folder, starts));
        }
        let rules = rules_of(vcx.core);
        for column in &mut self.ancestors {
            if !column.job.fits(rules) {
                column.read(vcx, rules);
            }
        }
        anew
    }

    /// A reading's message arrived; returns whether a column took it.
    pub(crate) fn receive(&mut self, read: ReadMsg) -> bool {
        match self.ancestors.iter_mut().find(|c| c.folder == read.msg.folder) {
            Some(column) => column.take(read),
            None => false,
        }
    }
}
