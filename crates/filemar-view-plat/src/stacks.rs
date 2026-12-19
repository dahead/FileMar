//! Building the shown part's level from the list, with related files (fs's `listing::stack_key`: one name with several
//! extensions, versions of one name) as one stack on one pedestal: the newest file in front, a count badge, the
//! pedestal as high as the size class of all its files together. Interacting with a stack fans it out: its files
//! stand side by side on pedestals of their own (the level makes room, the character stays where it is) until the
//! character walks away from them, when they gather into the stack again. Tagging, picking up and the context menu
//! of a stack take all its files.

use super::course::Course;
use crate::model::Signer;
use crate::model::{Entry, EntryKind, Level};
use filemar_fs::listing::{ItemIx, ItemVec, Row, Rows, SelectMode};
use filemar_view::built::{Built, ViewStamp};
use filemar_view::core::{IndexStamp, ItemRef};
use filemar_view::view_cx::{ViewMut, ViewRead};
use std::collections::HashMap;

/// What the shown items are drawn as besides their kind: the paintings' pictures by item and the load and index epoch
/// they are for, the stacks and duplicates of the shown part (for the shown items they were found in) and the stack
/// fanned out (its front file).
#[derive(Default)]
pub(crate) struct Exhibits {
    pub(crate) thumbs: HashMap<ItemIx, Vec<u32>>,
    pub(crate) thumbs_for: Option<IndexStamp>,
    stacks: Built<ViewStamp, Stacks>,
    pub(crate) fanned: Option<ItemRef>,
}

/// A file of a stack and its row in the list's order.
#[derive(Clone, Copy)]
pub(super) struct Stacked {
    pub(crate) item: ItemIx,
    pub(crate) pos: Row,
}

/// Related files shown as one: the file in front (the newest), the first one in the list's order (it gives the
/// stack its place) and all of them, the front file first.
pub(super) struct Stack {
    pub(crate) front: ItemIx,
    first: ItemIx,
    members: Vec<Stacked>,
}

impl Stack {
    /// The stack's files, the front file first.
    pub(crate) fn items(&self) -> impl Iterator<Item = ItemIx> + '_ {
        self.members.iter().map(|m| m.item)
    }

    pub(crate) fn len(&self) -> usize {
        self.members.len()
    }
}

/// The stacks of related files of the shown part (found by each of their files) and its duplicates, by list item.
#[derive(Default)]
pub(super) struct Stacks {
    stacks: Vec<Stack>,
    /// Each stacked file's stack, as its place in `stacks`.
    of: HashMap<ItemIx, usize>,
    /// The items that are duplicates in a comparison (critters in the cleanup mode).
    pub(crate) dupes: std::collections::HashSet<ItemIx>,
}

impl Stacks {
    /// The stack `item` belongs to.
    pub(crate) fn stack_of(&self, item: ItemIx) -> Option<&Stack> {
        self.of.get(&item).map(|&k| &self.stacks[k])
    }

    /// The stack `item` is the front file of.
    pub(crate) fn fronted_by(&self, item: ItemIx) -> Option<&Stack> {
        self.stack_of(item).filter(|s| s.front == item)
    }
}

impl Course {
    /// Lays out the shown part (`cleanup`: duplicates of a comparison are looked for), with the stacks found in
    /// `exhibits`.
    pub(crate) fn build(&mut self, vcx: &mut ViewMut<'_>, exhibits: &mut Exhibits, cleanup: bool) {
        let rows = self.part.rows(vcx.core.shown().view().len());
        exhibits.find_stacks(vcx, rows);
        let stamp = vcx.core.view_stamp();
        let st = exhibits.stacks.build(stamp);
        let fanned = exhibits.fanned.and_then(|r| vcx.core.content().resolve(r));
        let signer = Signer::new(vcx.core.shown().sort().key);
        let view = vcx.core.shown().view();
        let listing = vcx.core.listing();
        let mut entries: Vec<Entry> = Vec::with_capacity(rows.len());
        for pos in rows {
            let i = view[pos];
            let it = listing.item(i);
            let (hidden, sign) = (it.is_hidden(), signer.sign(listing, i));
            if it.is_dir() {
                entries.push(Entry { item: i, pos, hidden, sign, kind: EntryKind::House });
                continue;
            }
            let file = |size: u64, count: u32, fanned: bool| EntryKind::File { size, count, fanned };
            match st.stack_of(i) {
                // A later file of a stack: it stands in its stack, at the place of the stack's first file.
                Some(stack) if stack.first != i => {}
                Some(stack) if fanned == Some(stack.front) => {
                    for m in &stack.members {
                        let mi = listing.item(m.item);
                        let kind = file(mi.size, 1, true);
                        entries.push(Entry { item: m.item, pos: m.pos, hidden: mi.is_hidden(), sign, kind });
                    }
                }
                Some(stack) => {
                    let size = stack.items().map(|m| listing.item(m).size).sum();
                    let hidden = stack.items().all(|m| listing.item(m).is_hidden());
                    let kind = file(size, stack.len() as u32, false);
                    entries.push(Entry { item: stack.front, pos, hidden, sign, kind });
                }
                None => entries.push(Entry { item: i, pos, hidden, sign, kind: file(it.size, 1, false) }),
            }
        }
        let before = Rows::new(Row::FIRST, rows.start()).items(view);
        let file_before = before.iter().rev().find(|&&i| !listing.item(i).is_dir());
        let before = file_before.map(|&i| signer.sign(listing, i));
        self.level = Level::build(&entries, before);
        if cfg!(debug_assertions) {
            self.check_level(&vcx.read());
        }
        (self.at, self.house) = (None, None);
        let marks = if cleanup { vcx.duplicate_marks() } else { ItemVec::new() };
        let st = exhibits.stacks.build(stamp);
        st.dupes.clear();
        if marks.len() == vcx.core.listing().len() {
            let dupes = rows.items(vcx.core.shown().view()).iter().copied().filter(|&i| marks[i].is_some());
            st.dupes.extend(dupes);
        }
    }

    /// Debug builds: reports what the reachability check finds wrong with the level just built.
    fn check_level(&self, vcx: &ViewRead<'_>) {
        for problem in crate::model::check_reach(&self.level) {
            filemar_ui_base::trace::log(&format!("platformer level of {}: {problem:?}", vcx.core.folder().display()));
        }
    }
}

impl Exhibits {
    /// The stacks and duplicates of the shown part, while they were found for the items shown now.
    pub(crate) fn stacks_now(&self, vcx: &ViewRead<'_>) -> Option<&Stacks> {
        self.stacks.get(vcx.core.view_stamp())
    }

    /// Finds the stacks among the files of list rows `rows` (the newest file in front).
    fn find_stacks(&mut self, vcx: &mut ViewMut<'_>, rows: Rows) {
        let st = self.stacks.build(vcx.core.view_stamp());
        st.stacks.clear();
        st.of.clear();
        let files: Vec<Stacked> = rows
            .map(|pos| Stacked { item: vcx.core.shown().view()[pos], pos })
            .filter(|f| !vcx.core.listing().item(f.item).is_dir())
            .collect();
        for stack in filemar_fs::listing::stacks(files.iter().map(|f| vcx.core.listing().name(f.item))) {
            // In the list's order: the first file gives the stack its place.
            let mut members: Vec<Stacked> = stack.members.iter().map(|&k| files[k]).collect();
            let first = members[0].item;
            members.sort_by_key(|m| std::cmp::Reverse(vcx.core.listing().item(m.item).modified));
            for m in &members {
                st.of.insert(m.item, st.stacks.len());
            }
            st.stacks.push(Stack { front: members[0].item, first, members });
        }
        if self.fanned.and_then(|r| vcx.core.content().resolve(r)).is_none_or(|f| st.fronted_by(f).is_none()) {
            self.fanned = None;
        }
    }

    /// The files item `item` stands for in the level: a stack's (front file first), else itself; none between a
    /// change of the list and the next paint.
    pub(crate) fn members(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Vec<ItemIx> {
        let Some(st) = self.stacks_now(vcx) else { return Vec::new() };
        match st.stack_of(item) {
            Some(stack) if self.fanned_now(vcx) != Some(stack.front) => stack.items().collect(),
            _ => vec![item],
        }
    }

    /// The bytes of all files item `item` stands for.
    pub(crate) fn stack_bytes(&self, vcx: &ViewRead<'_>, item: ItemIx) -> u64 {
        self.members(vcx, item).iter().map(|&m| vcx.core.listing().item(m).size).sum()
    }

    /// The front file of the stack fanned out.
    fn fanned_now(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.fanned.and_then(|r| vcx.core.content().resolve(r))
    }

    /// The stack `item` is the front file of, unless it is fanned out.
    pub(crate) fn gathered(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<&Stack> {
        let stack = self.stacks_now(vcx)?.fronted_by(item)?;
        (self.fanned_now(vcx) != Some(item)).then_some(stack)
    }

    /// Toggles the files of item `item` (all of a stack's) in the selection: all join unless all were in it.
    pub(crate) fn toggle(&self, vcx: &mut ViewMut<'_>, item: ItemIx) {
        let members = self.members(&vcx.read(), item);
        let all = members.iter().all(|&m| vcx.core.sel().is_selected(m));
        for m in members {
            if all == vcx.core.sel().is_selected(m) {
                vcx.core.select().toggle(m);
            }
        }
        vcx.core.select().set_cursor(Some(item));
    }

    /// Puts all files of item `item` (a stack's) into the selection (`on`) or takes them out.
    pub(crate) fn set_all(&self, vcx: &mut ViewMut<'_>, item: ItemIx, on: bool) {
        let members = self.members(&vcx.read(), item);
        let mut select = vcx.core.select();
        for m in members {
            select.set(m, on);
        }
    }

    /// Shift+click on item `item`: the items in the list's order from the anchor (the item tagged last) to it, all
    /// files of its stack with it; `mode` says whether they replace the selection or join it (Ctrl as well).
    pub(crate) fn select_range(&self, vcx: &mut ViewMut<'_>, item: ItemIx, mode: SelectMode) {
        let Some(row) = filemar_fs::listing::row_of(vcx.core.shown().view(), item) else { return };
        let members = self.members(&vcx.read(), item);
        let mut select = vcx.core.select();
        select.range(row, mode);
        for m in members {
            select.set(m, true);
        }
    }

    /// Whether every file of item `item` is selected (a stack's flag shows then).
    pub(crate) fn all_selected(&self, vcx: &ViewRead<'_>, item: ItemIx) -> bool {
        match self.gathered(vcx, item) {
            Some(stack) => stack.items().all(|m| vcx.core.sel().is_selected(m)),
            None => vcx.core.sel().is_selected(item),
        }
    }
}
