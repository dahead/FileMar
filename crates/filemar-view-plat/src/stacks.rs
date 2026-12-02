//! Building the shown part's level from the list, with related files (fs's `listing::stack_key`: one name with several
//! extensions, versions of one name) as one stack on one pedestal: the newest file in front, a count badge, the
//! pedestal as high as the size class of all its files together. Interacting with a stack fans it out: its files
//! stand side by side on pedestals of their own (the level makes room, the character stays where it is) until the
//! character walks away from them, when they gather into the stack again. Tagging, picking up and the context menu
//! of a stack take all its files.

use super::course::Course;
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_scenes::plat::Signer;
use filemar_scenes::plat::{Entry, Level, PART_ITEMS};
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

/// The stacks of related files of the shown part and its duplicates, by list item.
#[derive(Default)]
pub(super) struct Stacks {
    /// The files of each stack by its front file (which comes first), and the front file by each of them.
    pub(crate) stacks: HashMap<ItemIx, Vec<ItemIx>>,
    pub(crate) stack_of: HashMap<ItemIx, ItemIx>,
    /// The first file of each stack in the list's order (by front file), and each stacked file's list position.
    stack_first: HashMap<ItemIx, ItemIx>,
    stack_pos: HashMap<ItemIx, usize>,
    /// The items that are duplicates in a comparison (critters in the cleanup mode).
    pub(crate) dupes: std::collections::HashSet<ItemIx>,
}

impl Course {
    /// Lays out the shown part (`cleanup`: duplicates of a comparison are looked for), with the stacks found in
    /// `exhibits`.
    pub(crate) fn build(&mut self, vcx: &mut ViewMut<'_>, exhibits: &mut Exhibits, cleanup: bool) {
        let start = (self.part * PART_ITEMS).min(vcx.core.shown().view().len());
        let end = (start + PART_ITEMS).min(vcx.core.shown().view().len());
        exhibits.find_stacks(vcx, start, end);
        let stamp = vcx.core.view_stamp();
        let st = exhibits.stacks.build(stamp);
        let fanned = exhibits.fanned.and_then(|r| vcx.core.content().resolve(r));
        let signer = Signer::new(vcx.core.shown().sort().key);
        let mut entries: Vec<Entry> = Vec::with_capacity(end - start);
        for (pos, &i) in vcx.core.shown().view()[start..end].iter().enumerate().map(|(k, i)| (start + k, i)) {
            let it = vcx.core.listing().item(i);
            let mut e = Entry {
                item: i,
                pos,
                folder: it.is_dir(),
                hidden: it.is_hidden(),
                sign: signer.sign(vcx.core.listing(), i),
                size: it.size,
                count: 1,
                fanned: false,
            };
            match st.stack_of.get(&i).copied() {
                // A later file of a stack: it stands in its stack, at the place of the stack's first file.
                Some(front) if st.stack_first.get(&front) != Some(&i) => continue,
                Some(front) if fanned == Some(front) => {
                    for &m in &st.stacks[&front] {
                        let mi = vcx.core.listing().item(m);
                        let pos = st.stack_pos.get(&m).copied().unwrap_or(pos);
                        let (size, hidden) = (mi.size, mi.is_hidden());
                        entries.push(Entry { item: m, pos, size, hidden, fanned: true, ..e });
                    }
                    continue;
                }
                Some(front) => {
                    let members = &st.stacks[&front];
                    e.item = front;
                    e.count = members.len() as u32;
                    e.size = members.iter().map(|&m| vcx.core.listing().item(m).size).sum();
                    e.hidden = members.iter().all(|&m| vcx.core.listing().item(m).is_hidden());
                }
                None => {}
            }
            entries.push(e);
        }
        let file_before =
            vcx.core.shown().view()[..start].iter().rev().find(|&&i| !vcx.core.listing().item(i).is_dir());
        let before = file_before.map(|&i| signer.sign(vcx.core.listing(), i));
        self.level = Level::build(&entries, before);
        if cfg!(debug_assertions) {
            self.check_level(&vcx.read());
        }
        (self.at, self.house) = (None, None);
        let marks = if cleanup { vcx.duplicate_marks() } else { ItemVec::new() };
        let st = exhibits.stacks.build(stamp);
        st.dupes.clear();
        if marks.len() == vcx.core.listing().len() {
            let dupes = vcx.core.shown().view()[start..end].iter().copied().filter(|&i| marks[i] != 0);
            st.dupes.extend(dupes);
        }
    }

    /// Debug builds: reports what the reachability check finds wrong with the level just built.
    fn check_level(&self, vcx: &ViewRead<'_>) {
        for problem in filemar_scenes::plat::check_reach(&self.level) {
            filemar_ui_base::trace::log(&format!("platformer level of {}: {problem:?}", vcx.core.folder().display()));
        }
    }
}

impl Exhibits {
    /// The stacks and duplicates of the shown part, while they were found for the items shown now.
    pub(crate) fn stacks_now(&self, vcx: &ViewRead<'_>) -> Option<&Stacks> {
        self.stacks.get(vcx.core.view_stamp())
    }

    /// Finds the stacks among the files of list positions `start..end` (the newest file in front).
    fn find_stacks(&mut self, vcx: &mut ViewMut<'_>, start: usize, end: usize) {
        let st = self.stacks.build(vcx.core.view_stamp());
        st.stacks.clear();
        st.stack_of.clear();
        st.stack_first.clear();
        st.stack_pos.clear();
        let files: Vec<(usize, ItemIx)> = (start..end)
            .map(|pos| (pos, vcx.core.shown().view()[pos]))
            .filter(|&(_, i)| !vcx.core.listing().item(i).is_dir())
            .collect();
        let leaders = filemar_fs::listing::stack_leaders(files.iter().map(|&(_, i)| vcx.core.listing().name(i)));
        let mut groups: HashMap<usize, Vec<(usize, ItemIx)>> = HashMap::new();
        for (k, &leader) in leaders.iter().enumerate() {
            groups.entry(leader).or_default().push(files[k]);
        }
        for group in groups.into_values().filter(|m| m.len() > 1) {
            // In the list's order: the first file gives the stack its place.
            let first = group[0].1;
            let mut members: Vec<ItemIx> = group.iter().map(|&(_, i)| i).collect();
            members.sort_by_key(|&m| std::cmp::Reverse(vcx.core.listing().item(m).modified));
            let front = members[0];
            for &(pos, m) in &group {
                st.stack_of.insert(m, front);
                st.stack_pos.insert(m, pos);
            }
            st.stack_first.insert(front, first);
            st.stacks.insert(front, members);
        }
        if self.fanned.and_then(|r| vcx.core.content().resolve(r)).is_none_or(|f| !st.stacks.contains_key(&f)) {
            self.fanned = None;
        }
    }

    /// The files item `item` stands for in the level: a stack's (front file first), else itself; none between a
    /// change of the list and the next paint.
    pub(crate) fn members(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Vec<ItemIx> {
        let Some(st) = self.stacks_now(vcx) else { return Vec::new() };
        match st.stack_of.get(&item) {
            Some(front) if self.fanned_now(vcx) != Some(*front) => st.stacks[front].clone(),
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

    /// Whether `item` is the front file of a stack that is not fanned out.
    pub(crate) fn is_stack(&self, vcx: &ViewRead<'_>, item: ItemIx) -> bool {
        self.stacks_now(vcx).is_some_and(|st| st.stacks.contains_key(&item)) && self.fanned_now(vcx) != Some(item)
    }

    /// Toggles the files of item `item` (all of a stack's) in the selection: all join unless all were in it.
    pub(crate) fn toggle(&self, vcx: &mut ViewMut<'_>, item: ItemIx) {
        let members = self.members(&vcx.read(), item);
        let all = members.iter().all(|&m| vcx.core.sel().is_selected(m));
        for m in members {
            if all == vcx.core.sel().is_selected(m) {
                vcx.core.sel_mut().toggle(m);
            }
        }
        vcx.core.sel_mut().set_cursor(Some(item));
    }

    /// Whether every file of item `item` is selected (a stack's flag shows then).
    pub(crate) fn all_selected(&self, vcx: &ViewRead<'_>, item: ItemIx) -> bool {
        match self.stacks_now(vcx).and_then(|st| st.stacks.get(&item)) {
            Some(members) if self.fanned_now(vcx) != Some(item) => {
                members.iter().all(|&m| vcx.core.sel().is_selected(m))
            }
            _ => vcx.core.sel().is_selected(item),
        }
    }
}
