//! Building the shown part's level from the list, with related files (core `stack`: one name with several
//! extensions, versions of one name) as one stack on one pedestal: the newest file in front, a count badge, the
//! pedestal as high as the size class of all its files together. Interacting with a stack fans it out: its files
//! stand side by side on pedestals of their own (the level makes room, the character stays where it is) until the
//! character walks away from them, when they gather into the stack again. Tagging, picking up and the context menu
//! of a stack take all its files.

use super::Plat;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::theme::plat as tp;
use filemar_core::plat::level::{Entry, FILE_W, Level, PART_ITEMS};
use filemar_core::plat::sign::Signer;
use std::collections::HashMap;

impl Plat {
    /// Lays out the shown part (`cleanup`: duplicates of a comparison are looked for).
    pub(super) fn build(&mut self, vcx: &mut ViewMut<'_>, cleanup: bool) {
        let start = (self.part * PART_ITEMS).min(vcx.core.view.len());
        let end = (start + PART_ITEMS).min(vcx.core.view.len());
        self.find_stacks(vcx, start, end);
        let signer = Signer::new(vcx.core.sort.key);
        let mut entries: Vec<Entry> = Vec::with_capacity(end - start);
        for (pos, &i) in vcx.core.view[start..end].iter().enumerate().map(|(k, i)| (start + k, i)) {
            let it = vcx.core.listing.item(i as usize);
            let mut e = Entry {
                item: i,
                pos,
                folder: it.is_dir(),
                hidden: it.is_hidden(),
                sign: signer.sign(&vcx.core.listing, i as usize),
                size: it.size,
                count: 1,
                fanned: false,
            };
            match self.stack_of.get(&i).copied() {
                // A later file of a stack: it stands in its stack, at the place of the stack's first file.
                Some(front) if self.stack_first.get(&front) != Some(&i) => continue,
                Some(front) if self.fanned == Some(front) => {
                    for &m in &self.stacks[&front] {
                        let mi = vcx.core.listing.item(m as usize);
                        let pos = self.stack_pos.get(&m).copied().unwrap_or(pos);
                        let (size, hidden) = (mi.size, mi.is_hidden());
                        entries.push(Entry { item: m, pos, size, hidden, fanned: true, ..e });
                    }
                    continue;
                }
                Some(front) => {
                    let members = &self.stacks[&front];
                    e.item = front;
                    e.count = members.len() as u32;
                    e.size = members.iter().map(|&m| vcx.core.listing.item(m as usize).size).sum();
                    e.hidden = members.iter().all(|&m| vcx.core.listing.item(m as usize).is_hidden());
                }
                None => {}
            }
            entries.push(e);
        }
        let file_before = vcx.core.view[..start].iter().rev().find(|&&i| !vcx.core.listing.item(i as usize).is_dir());
        let before = file_before.map(|&i| signer.sign(&vcx.core.listing, i as usize));
        self.level = Level::build(&entries, before);
        if cfg!(debug_assertions) {
            self.check_level(&vcx.read());
        }
        (self.at, self.house) = (None, None);
        self.dupes.clear();
        let marks = if cleanup { vcx.duplicate_marks() } else { Vec::new() };
        if marks.len() == vcx.core.listing.len() {
            let dupes = vcx.core.view[start..end].iter().copied().filter(|&i| marks[i as usize] != 0);
            self.dupes.extend(dupes);
        }
    }

    /// Debug builds: reports what the reachability check finds wrong with the level just built.
    fn check_level(&self, vcx: &ViewRead<'_>) {
        for problem in filemar_core::plat::reach::check(&self.level) {
            eprintln!("platformer level of {}: {problem:?}", vcx.core.folder.display());
        }
    }

    /// Finds the stacks among the files of list positions `start..end` (the newest file in front).
    fn find_stacks(&mut self, vcx: &mut ViewMut<'_>, start: usize, end: usize) {
        self.stacks.clear();
        self.stack_of.clear();
        self.stack_first.clear();
        self.stack_pos.clear();
        let files: Vec<(usize, u32)> = (start..end)
            .map(|pos| (pos, vcx.core.view[pos]))
            .filter(|&(_, i)| !vcx.core.listing.item(i as usize).is_dir())
            .collect();
        let leaders = filemar_core::stack::leaders(files.iter().map(|&(_, i)| vcx.core.listing.name(i as usize)));
        let mut groups: HashMap<usize, Vec<(usize, u32)>> = HashMap::new();
        for (k, &leader) in leaders.iter().enumerate() {
            groups.entry(leader).or_default().push(files[k]);
        }
        for group in groups.into_values().filter(|m| m.len() > 1) {
            // In the list's order: the first file gives the stack its place.
            let first = group[0].1;
            let mut members: Vec<u32> = group.iter().map(|&(_, i)| i).collect();
            members.sort_by_key(|&m| std::cmp::Reverse(vcx.core.listing.item(m as usize).modified));
            let front = members[0];
            for &(pos, m) in &group {
                self.stack_of.insert(m, front);
                self.stack_pos.insert(m, pos);
            }
            self.stack_first.insert(front, first);
            self.stacks.insert(front, members);
        }
        if self.fanned.is_some_and(|f| !self.stacks.contains_key(&f)) {
            self.fanned = None;
        }
    }

    /// The files item `item` stands for in the level: a stack's (front file first), else itself.
    pub(super) fn members(&self, item: u32) -> Vec<u32> {
        match self.stack_of.get(&item) {
            Some(front) if self.fanned != Some(*front) => self.stacks[front].clone(),
            _ => vec![item],
        }
    }

    /// The bytes of all files item `item` stands for.
    pub(super) fn stack_bytes(&self, vcx: &ViewRead<'_>, item: u32) -> u64 {
        self.members(item).iter().map(|&m| vcx.core.listing.item(m as usize).size).sum()
    }

    /// Whether `item` is the front file of a stack that is not fanned out.
    pub(super) fn is_stack(&self, item: u32) -> bool {
        self.stacks.contains_key(&item) && self.fanned != Some(item)
    }

    /// Fans the stack of front file `front` out (the one fanned before gathers again).
    pub(super) fn fan_out(&mut self, vcx: &mut ViewMut<'_>, front: u32, cx: &gpui::App) {
        self.fanned = Some(front);
        self.built = None;
        self.sync(vcx, cx);
    }

    /// Gathers the fanned stack again once the character is a slot away from its files.
    pub(super) fn gather(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        let Some((x0, x1)) = self.fanned_range() else { return };
        let x = self.body.x;
        if x < x0 - FILE_W * tp::GATHER_SLOTS || x > x1 + FILE_W * tp::GATHER_SLOTS {
            self.fanned = None;
            self.built = None;
            self.sync(vcx, cx);
        }
    }

    /// The slots of the fanned-out stack's files (tiles).
    pub(super) fn fanned_range(&self) -> Option<(f32, f32)> {
        let objects = &self.level.objects;
        let first = objects.iter().find(|o| o.fanned)?;
        let last = objects.iter().rfind(|o| o.fanned)?;
        Some((first.x0, last.x1))
    }

    /// Toggles the files of item `item` (all of a stack's) in the selection: all join unless all were in it.
    pub(super) fn toggle(&mut self, vcx: &mut ViewMut<'_>, item: u32) {
        let members = self.members(item);
        let all = members.iter().all(|&m| vcx.core.sel.is_selected(m));
        for m in members {
            if all == vcx.core.sel.is_selected(m) {
                vcx.core.sel.toggle(m);
            }
        }
        vcx.core.sel.cursor = Some(item);
    }

    /// Whether every file of item `item` is selected (a stack's flag shows then).
    pub(super) fn all_selected(&self, vcx: &ViewRead<'_>, item: u32) -> bool {
        match self.stacks.get(&item) {
            Some(members) if self.fanned != Some(item) => members.iter().all(|&m| vcx.core.sel.is_selected(m)),
            _ => vcx.core.sel.is_selected(item),
        }
    }
}
