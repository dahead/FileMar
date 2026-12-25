//! The columns the view reads itself: one per folder on the way to the shown folder, and the peek column of the
//! folder under the cursor, shown once the cursor rested on it ([`Sides`], kept fitting the tab's folder and the
//! cursor in each paint). The listings read last are kept, so a folder met again shows its column at once and is read
//! again behind it. A column is read again when the list's rules change, when the user refreshes the list and when
//! filemar itself changed its folder; it has no watcher, so what another program changes in a parent folder shows
//! after a refresh. Each ([`SideColumn`]) is read on a worker of its own through the app (a folder on this computer,
//! inside an archive or on a server) and sorted by the list's rules, with the tags the tag index knows for its items;
//! a reading the column no longer waits for (another folder, other rules) is cancelled and its result dropped. One
//! item of all side columns can be picked for the item commands. Virtual places (This PC, the trash, a tag, search
//! results) have no side columns.

use crate::model::{
    CollapsedGroups, ColumnChain, ColumnId, ColumnRole, ListingCache, ListingRules, ReadFailure, SideGrouping,
    SideListing, SideRows, SideState, read_side,
};
use crate::theme as tc;
use filemar_core::navigation::FavoriteTarget;
use filemar_fs::listing::{Hidden, ItemKind, Row};
use filemar_fs::path::{ItemPath, PathCase, Place};
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::theme::metrics as m;
use filemar_view::layout::{GroupIx, GroupStarts, Layout, PlacedHead};
use filemar_view::rows::{GroupAction, GroupFold, GroupHead, HeadActions};
use filemar_view::scan_job::{OfRun, ScanJob};
use filemar_view::scroll::ScrollState;
use filemar_view::view_cx::ViewMut;
use gpui::App;
use std::ffi::{OsStr, OsString};
use std::sync::Arc;

/// What a reading sends back: the folder read and its items, or why there are none.
pub(crate) struct ColumnRead {
    folder: Place,
    result: Result<SideListing, ReadFailure>,
}

/// A reading's message: its result with the run it was started in.
pub(crate) type ReadMsg = OfRun<ColumnRead>;

/// A column the view reads itself.
pub(crate) struct SideColumn {
    pub(crate) folder: Place,
    pub(crate) role: ColumnRole,
    pub(crate) state: SideState,
    /// The groups the user collapsed in the column.
    pub(crate) collapsed: CollapsedGroups,
    /// What the column shows of its listing: the items of its open groups and the groups' heads.
    pub(crate) rows: SideRows,
    /// The position of the item the way leads through among the shown ones, if it is shown.
    pub(crate) marked: Option<usize>,
    /// The picked item, if it is one of this column's.
    picked: Option<Picked>,
    pub(crate) scroll: ScrollState,
    /// The marked row is brought into view at the next paint that shows items.
    pub(crate) reveal: bool,
    /// The column without the hairline at its right edge, in window coordinates, and where its rows and groups'
    /// heads lay in it (in content coordinates), in the last paint.
    pub(crate) body: Rect,
    pub(crate) layout: Layout,
    /// The reading of the folder, and what it reads (or last read) for.
    job: ScanJob<ReadFor>,
}

/// What a column's reading is for: the list's rules, and the refresh of the list it belongs to (F5 reads every
/// column again).
#[derive(Clone, Copy, PartialEq, Eq)]
struct ReadFor {
    rules: ListingRules,
    refreshes: u64,
}

/// Where in a side column a dragged item would land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropAt {
    /// In the folder shown in this row.
    Row(usize),
    /// In the column's own folder.
    Column,
}

/// An item of a side column the pointer met.
pub(crate) struct SideItem {
    pub(crate) name: OsString,
    /// Where it lies.
    pub(crate) place: Place,
    pub(crate) kind: ItemKind,
}

impl SideItem {
    pub(crate) fn is_folder(&self) -> bool {
        self.kind.is_folder()
    }
}

/// The item the user picked in a side column, which the item commands and a drag act on: its name, by which it is
/// found again when the column's rows change, and the row it is shown in.
struct Picked {
    name: OsString,
    row: usize,
}

impl SideColumn {
    /// A column for `folder`, showing `kept` (a listing read earlier) until its reading arrives.
    fn new(folder: Place, role: ColumnRole, kept: Option<Arc<SideListing>>) -> SideColumn {
        let mut column = SideColumn::empty(folder, role);
        if let Some(side) = kept {
            column.state = SideState::Ready(side);
            column.arrange();
        }
        column
    }

    fn empty(folder: Place, role: ColumnRole) -> SideColumn {
        SideColumn {
            folder,
            role,
            state: SideState::Loading,
            collapsed: CollapsedGroups::default(),
            rows: SideRows::default(),
            marked: None,
            picked: None,
            scroll: ScrollState::default(),
            reveal: true,
            body: Rect::default(),
            layout: Layout::Details {
                row_h: m::LIST_ROW_HEIGHT,
                top: m::LIST_MARGIN,
                width: 0.0,
                groups: GroupStarts::none(),
            },
            job: ScanJob::default(),
        }
    }

    /// Where the column's content starts in the window in the last paint.
    pub(crate) fn origin(&self) -> V2 {
        self.body.min - self.scroll.offset
    }

    /// Window point `p` lies on the column's rows, not on its scroll bar.
    fn on_rows(&self, p: V2) -> bool {
        matches!(self.state, SideState::Ready(_)) && self.body.contains(p) && !self.scroll.on_bar(p)
    }

    /// The column's body in content coordinates in the last paint: the part of its rows in view.
    pub(crate) fn seen(&self) -> Rect {
        self.body.translate(V2::ZERO - self.origin())
    }

    /// The row under window point `p`, not on the scroll bar nor under the pinned group head.
    pub(crate) fn row_at(&self, p: V2) -> Option<usize> {
        if !self.on_rows(p) {
            return None;
        }
        let (n, at) = (self.rows.items().len(), p - self.origin());
        if self.layout.on_pinned_head(at, self.seen(), n) {
            return None;
        }
        self.layout.hit(at, n).map(Row::as_usize).filter(|&row| row < n)
    }

    /// The group whose head's fold button is under window point `p`.
    pub(crate) fn fold_at(&self, p: V2) -> Option<GroupIx> {
        if !self.on_rows(p) {
            return None;
        }
        let n = self.rows.items().len();
        let placed = self.layout.head_at(p - self.origin(), self.seen(), n)?;
        let action = self.head(placed).action_at(p);
        (action == Some(GroupAction::ToggleCollapsed)).then_some(placed.group)
    }

    /// The head `placed` (content coordinates, in the last paint's layout) on screen: it offers only folding, as
    /// the column's rows select nothing.
    pub(crate) fn head(&self, placed: PlacedHead) -> GroupHead {
        let n = self.rows.items().len();
        let fold = GroupFold::of(self.rows.starts().rows(placed.group, n));
        GroupHead::new(placed.translate(self.origin()), fold, HeadActions::FoldOnly)
    }

    /// Collapses group `group` or shows its items again.
    pub(crate) fn toggle_group(&mut self, group: GroupIx) {
        if let Some(label) = self.rows.label(group) {
            // A head collapsed while pinned stays in view: it keeps its place in the content, above the rows.
            self.scroll.show(self.layout.group_head(group, self.rows.items().len()), 0.0);
            self.collapsed.toggle(label);
            self.arrange();
        }
    }

    /// The names of the shown items (none while the folder is not read).
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        let side = match &self.state {
            SideState::Ready(side) => Some(side),
            SideState::Loading | SideState::Failed(_) => None,
        };
        side.into_iter().flat_map(|side| self.rows.items().iter().map(|&item| side.listing().name(item)))
    }

    /// The item shown in row `row`.
    pub(crate) fn item(&self, row: usize) -> Option<SideItem> {
        let SideState::Ready(side) = &self.state else { return None };
        let (listing, &item) = (side.listing(), self.rows.items().get(row)?);
        let name = listing.os_name(item).to_os_string();
        Some(SideItem { place: self.folder.entry(&name)?, name, kind: listing.item(item).kind() })
    }

    /// Row `row` on screen in the last paint (it may lie outside the column's body).
    pub(crate) fn row_rect(&self, row: usize) -> Rect {
        self.layout.item_rect(Row::new(row)).translate(self.origin())
    }

    /// The row of the picked item.
    pub(crate) fn picked_row(&self) -> Option<usize> {
        self.picked.as_ref().map(|picked| picked.row)
    }

    /// The row that shows the item named `name` (`None`: gone, hidden or in a collapsed group).
    fn row_of(&self, name: &OsStr) -> Option<usize> {
        let SideState::Ready(side) = &self.state else { return None };
        let item = side.find(name)?;
        self.rows.items().iter().position(|&i| i == item)
    }

    /// The column is for `role` from now on: another marked row comes into view.
    fn set_role(&mut self, role: ColumnRole) {
        if self.role != role {
            self.role = role;
            self.reveal = true;
            self.mark();
        }
    }

    /// Makes the rows the column shows from its listing and its collapsed groups, and finds the marked row again.
    fn arrange(&mut self) {
        self.rows = match &self.state {
            SideState::Ready(side) => SideRows::of(side, &self.collapsed),
            SideState::Loading | SideState::Failed(_) => SideRows::default(),
        };
        self.mark();
        self.picked = self.picked.take().and_then(|Picked { name, .. }| {
            let row = self.row_of(&name)?;
            Some(Picked { name, row })
        });
    }

    /// Finds the marked row again (the role or the rows changed); an item in a collapsed group is not marked.
    fn mark(&mut self) {
        self.marked = match &self.role {
            ColumnRole::Ancestor { child } => self.row_of(child),
            ColumnRole::Peek => None,
        };
    }

    /// Reads the folder for `read` on a worker; what the column shows stays until the reading arrives.
    fn read(&mut self, vcx: &ViewMut<'_>, read: ReadFor) {
        let rules = read.rules;
        self.job.restart();
        self.job.set_source(Some(read));
        let (run, control) = self.job.start();
        let (send, host) = (vcx.core.view_sender(crate::ID), vcx.host());
        let folder = self.folder.clone();
        let (failed, unread) = (send.clone(), folder.clone());
        let started = filemar_ui_base::worker::spawn("columns-read", move || {
            let tagged_under = |dir| host.tags_under(dir);
            let (columns, case) = (host.columns(), host.path_case());
            let result = read_side(&folder, |dir| host.list_folder(dir, &control), tagged_under, rules, columns, case);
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
        self.arrange();
        true
    }
}

/// The rules the list's own items are shown by.
fn rules_of(vcx: &ViewMut<'_>) -> ListingRules {
    let shown = vcx.core.shown();
    ListingRules {
        sort: shown.sort(),
        folders: shown.folders(),
        hidden: Hidden::from_show_hidden(shown.show_hidden()),
        groups: SideGrouping::of(vcx.row_facts().groups().by),
    }
}

#[derive(Default)]
pub(crate) struct Sides {
    /// The folder the columns lead to and how many places could have started the chain when they were made
    /// (`None`: the tab shows a virtual place).
    made_for: Option<(Place, usize)>,
    /// The folders on the way to the shown folder, from the chain's start.
    ancestors: Vec<SideColumn>,
    /// The folder under the cursor, in the column after the shown folder's.
    peek: Option<SideColumn>,
    /// The folder under the cursor that has no column yet, and since when the cursor rests on it.
    resting: Option<(Place, f64)>,
    /// The listings read last.
    cache: ListingCache,
    /// The list's refresh the kept listings were read after.
    seen_refreshes: u64,
}

impl Sides {
    /// Whether the folder under the cursor has a column after the shown folder's, or gets one once the cursor rested
    /// on it: only then the strip keeps room for it.
    pub(crate) fn peeking(&self) -> bool {
        self.peek.is_some() || self.resting.is_some()
    }

    /// The shown folder's column: the one after the folders on the way.
    pub(crate) fn active(&self) -> ColumnId {
        ColumnId::new(self.ancestors.len())
    }

    /// The column of the folder under the cursor: the one after the shown folder's.
    fn peek_id(&self) -> ColumnId {
        ColumnId::new(self.ancestors.len() + 1)
    }

    /// The shown folder (`None`: a virtual place).
    pub(crate) fn folder(&self) -> Option<&Place> {
        self.made_for.as_ref().map(|(folder, _)| folder)
    }

    /// The folder column `id` shows (`None`: no column there, or the shown one is a virtual place).
    pub(crate) fn folder_of(&self, id: ColumnId) -> Option<&Place> {
        if id == self.active() { self.folder() } else { self.column(id).map(|column| &column.folder) }
    }

    /// The side column at `id` (`None`: the shown folder's column, or none).
    pub(crate) fn column(&self, id: ColumnId) -> Option<&SideColumn> {
        if id == self.peek_id() { self.peek.as_ref() } else { self.ancestors.get(id.position()) }
    }

    pub(crate) fn column_mut(&mut self, id: ColumnId) -> Option<&mut SideColumn> {
        if id == self.peek_id() { self.peek.as_mut() } else { self.ancestors.get_mut(id.position()) }
    }

    /// Every side column with its place in the strip, from the left.
    pub(crate) fn columns(&self) -> impl Iterator<Item = (ColumnId, &SideColumn)> {
        let peek = self.peek_id();
        let ancestors = self.ancestors.iter().enumerate().map(|(at, column)| (ColumnId::new(at), column));
        ancestors.chain(self.peek.iter().map(move |column| (peek, column)))
    }

    /// [`Self::columns`], to change them.
    pub(crate) fn columns_mut(&mut self) -> impl Iterator<Item = (ColumnId, &mut SideColumn)> {
        let peek = self.peek_id();
        let ancestors = self.ancestors.iter_mut().enumerate().map(|(at, column)| (ColumnId::new(at), column));
        ancestors.chain(self.peek.iter_mut().map(move |column| (peek, column)))
    }

    /// Picks the item in row `row` of column `id`, in place of the one picked before; returns whether there is one.
    pub(crate) fn pick(&mut self, id: ColumnId, row: usize) -> bool {
        self.drop_pick();
        let Some(column) = self.column_mut(id) else { return false };
        column.picked = column.item(row).map(|item| Picked { name: item.name, row });
        column.picked.is_some()
    }

    /// Lets the picked item go; returns whether there was one.
    pub(crate) fn drop_pick(&mut self) -> bool {
        self.columns_mut().fold(false, |any, (_, column)| column.picked.take().is_some() || any)
    }

    /// The picked item: its column and its row there.
    pub(crate) fn picked(&self) -> Option<(&SideColumn, usize)> {
        self.columns().find_map(|(_, column)| Some((column, column.picked_row()?)))
    }

    /// Scrolls the column of the picked item so its row is in view.
    pub(crate) fn reveal_pick(&mut self) {
        for (_, column) in self.columns_mut() {
            if let Some(row) = column.picked_row() {
                column.scroll.show(column.layout.reveal_rect(Row::new(row)), 0.0);
            }
        }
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
        let folder = vcx.core.place().filter(|place| !vcx.status().in_search && !place.is_virtual()).cloned();
        let Some(folder) = folder else {
            self.ancestors.clear();
            (self.peek, self.resting) = (None, None);
            return self.made_for.take().is_some();
        };
        let host = vcx.host();
        let (locations, favorites) = (host.locations(cx), &host.prefs(cx).favorites);
        let starts = locations.len() + favorites.len();
        let rules = rules_of(vcx);
        let anew = !self.made_for.as_ref().is_some_and(|(made, n)| *made == folder && *n == starts);
        if anew {
            // The navigation pane's places: the locations, and the favorites that are folders.
            let pinned = favorites.iter().filter_map(|favorite| match favorite.target() {
                FavoriteTarget::Folder(place) => Some(place.clone()),
                FavoriteTarget::File(_) => None,
            });
            let places: Vec<Place> = locations.iter().map(|l| Place::Folder(l.path.clone())).chain(pinned).collect();
            let chain = ColumnChain::to(&folder, &places, host.path_case());
            let mut old = std::mem::take(&mut self.ancestors);
            for link in chain.links() {
                let role = ColumnRole::Ancestor { child: link.child.clone() };
                let kept = old.iter().position(|c| c.folder == link.folder).map(|at| old.swap_remove(at));
                let column = match kept {
                    Some(mut column) => {
                        column.set_role(role);
                        column
                    }
                    None => {
                        let kept = self.cache.get(&link.folder, rules);
                        SideColumn::new(link.folder.clone(), role, kept)
                    }
                };
                self.ancestors.push(column);
            }
            if self.folder() != Some(&folder) {
                self.drop_pick();
            }
            self.made_for = Some((folder, starts));
        }
        let read = ReadFor { rules, refreshes: vcx.core.content().refresh_generation() };
        if self.seen_refreshes != read.refreshes {
            self.seen_refreshes = read.refreshes;
            self.cache.clear();
        }
        self.sync_peek(vcx, rules);
        // The list's selection and a picked item replace each other.
        if vcx.core.has_selection() {
            self.drop_pick();
        }
        // The list's own reading logs in to a server first: were it refused, every column would try once more.
        let list = vcx.read();
        if list.core.place_is(Place::is_remote) && (list.is_loading() || list.status().read_failed) {
            return anew;
        }
        for (_, column) in self.columns_mut() {
            if !column.job.fits(read) {
                column.read(vcx, read);
            }
        }
        anew
    }

    /// File operations (or another window) changed `folders`: the columns of those folders are read again at the
    /// next paint, and their kept listings go. Returns whether a column is among them.
    pub(crate) fn folders_changed(&mut self, folders: &[ItemPath], case: PathCase) -> bool {
        let mut any = false;
        for folder in folders.iter().cloned().map(Place::from) {
            let folder = &folder;
            self.cache.forget(folder, case);
            for (_, column) in self.columns_mut().filter(|(_, column)| column.folder.same(folder, case)) {
                column.job.set_source(None);
                any = true;
            }
        }
        any
    }

    /// Keeps the peek column fitting the cursor: it shows the folder under the cursor while that is the only item
    /// selected (or nothing is), once the cursor rested on it for [`tc::PEEK_WAIT`], and at once where its listing
    /// is kept from an earlier reading. Moving the cursor on empties it.
    fn sync_peek(&mut self, vcx: &mut ViewMut<'_>, rules: ListingRules) {
        let core = &*vcx.core;
        let alone = |item| core.sel().count() == 0 || (core.sel().count() == 1 && core.sel().is_selected(item));
        let cursor = core.sel().cursor().filter(|&item| core.listing().item(item).is_dir() && alone(item));
        let Some(folder) = cursor.and_then(|item| vcx.item_place(item)).filter(|place| !place.is_virtual()) else {
            (self.peek, self.resting) = (None, None);
            return;
        };
        if self.peek.as_ref().is_some_and(|peek| peek.folder == folder) {
            self.resting = None;
            return;
        }
        self.peek = None;
        let now = filemar_ui_base::anim::now();
        let since = match &self.resting {
            Some((resting, since)) if *resting == folder => *since,
            _ => now,
        };
        let wait = tc::PEEK_WAIT.as_secs_f64() - (now - since);
        let kept = self.cache.get(&folder, rules);
        if kept.is_some() || wait <= 0.0 {
            self.resting = None;
            self.peek = Some(SideColumn::new(folder, ColumnRole::Peek, kept));
        } else {
            self.resting = Some((folder, since));
            vcx.repaint_after(std::time::Duration::from_secs_f64(wait));
        }
    }

    /// A reading's message arrived; returns whether a column took it. What it read is kept for the next time its
    /// folder has a column.
    pub(crate) fn receive(&mut self, read: ReadMsg) -> bool {
        let Some((_, column)) = self.columns_mut().find(|(_, c)| c.folder == read.msg.folder) else { return false };
        if !column.take(read) {
            return false;
        }
        if let (SideState::Ready(side), Some(read)) = (&column.state, column.job.source()) {
            let (folder, side) = (column.folder.clone(), side.clone());
            self.cache.put(folder, read.rules, side);
        }
        true
    }
}
