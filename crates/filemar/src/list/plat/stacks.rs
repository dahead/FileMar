//! Building the shown part's level from the list, with related files (core `stack`: one name with several
//! extensions, versions of one name) as one stack on one pedestal: the newest file in front, a count badge, the
//! pedestal as high as the size class of all its files together. Interacting with a stack fans it out: its files
//! stand side by side on pedestals of their own (the level makes room, the character stays where it is) until the
//! character walks away from them, when they gather into the stack again. Tagging, picking up and the context menu
//! of a stack take all its files.

use super::super::FileList;
use crate::theme::plat as tp;
use filemar_core::plat::level::{Entry, FILE_W, Level, PART_ITEMS};
use filemar_core::plat::sign::Signer;
use std::collections::HashMap;

impl FileList {
    /// Lays out the shown part (`cleanup`: duplicates of a comparison are looked for).
    pub(super) fn plat_build(&mut self, cleanup: bool) {
        let start = (self.views.plat.part * PART_ITEMS).min(self.core.view.len());
        let end = (start + PART_ITEMS).min(self.core.view.len());
        self.plat_find_stacks(start, end);
        let signer = Signer::new(self.core.sort.key);
        let mut entries: Vec<Entry> = Vec::with_capacity(end - start);
        for (pos, &i) in self.core.view[start..end].iter().enumerate().map(|(k, i)| (start + k, i)) {
            let it = self.core.listing.item(i as usize);
            let mut e = Entry {
                item: i,
                pos,
                folder: it.is_dir(),
                hidden: it.is_hidden(),
                sign: signer.sign(&self.core.listing, i as usize),
                size: it.size,
                count: 1,
                fanned: false,
            };
            match self.views.plat.stack_of.get(&i).copied() {
                // A later file of a stack: it stands in its stack, at the place of the stack's first file.
                Some(front) if self.views.plat.stack_first.get(&front) != Some(&i) => continue,
                Some(front) if self.views.plat.fanned == Some(front) => {
                    for &m in &self.views.plat.stacks[&front] {
                        let mi = self.core.listing.item(m as usize);
                        let pos = self.views.plat.stack_pos.get(&m).copied().unwrap_or(pos);
                        let (size, hidden) = (mi.size, mi.is_hidden());
                        entries.push(Entry { item: m, pos, size, hidden, fanned: true, ..e });
                    }
                    continue;
                }
                Some(front) => {
                    let members = &self.views.plat.stacks[&front];
                    e.item = front;
                    e.count = members.len() as u32;
                    e.size = members.iter().map(|&m| self.core.listing.item(m as usize).size).sum();
                    e.hidden = members.iter().all(|&m| self.core.listing.item(m as usize).is_hidden());
                }
                None => {}
            }
            entries.push(e);
        }
        let file_before = self.core.view[..start].iter().rev().find(|&&i| !self.core.listing.item(i as usize).is_dir());
        let before = file_before.map(|&i| signer.sign(&self.core.listing, i as usize));
        self.views.plat.level = Level::build(&entries, before);
        if cfg!(debug_assertions) {
            self.plat_check_level();
        }
        (self.views.plat.at, self.views.plat.house) = (None, None);
        self.views.plat.dupes.clear();
        let marks = if cleanup { self.duplicate_marks() } else { Vec::new() };
        if marks.len() == self.core.listing.len() {
            let dupes = self.core.view[start..end].iter().copied().filter(|&i| marks[i as usize] != 0);
            self.views.plat.dupes.extend(dupes);
        }
    }

    /// Debug builds: reports what the reachability check finds wrong with the level just built.
    fn plat_check_level(&self) {
        for problem in filemar_core::plat::reach::check(&self.views.plat.level) {
            eprintln!("platformer level of {}: {problem:?}", self.core.folder.display());
        }
    }

    /// Finds the stacks among the files of list positions `start..end` (the newest file in front).
    fn plat_find_stacks(&mut self, start: usize, end: usize) {
        self.views.plat.stacks.clear();
        self.views.plat.stack_of.clear();
        self.views.plat.stack_first.clear();
        self.views.plat.stack_pos.clear();
        let files: Vec<(usize, u32)> = (start..end)
            .map(|pos| (pos, self.core.view[pos]))
            .filter(|&(_, i)| !self.core.listing.item(i as usize).is_dir())
            .collect();
        let leaders = filemar_core::stack::leaders(files.iter().map(|&(_, i)| self.core.listing.name(i as usize)));
        let mut groups: HashMap<usize, Vec<(usize, u32)>> = HashMap::new();
        for (k, &leader) in leaders.iter().enumerate() {
            groups.entry(leader).or_default().push(files[k]);
        }
        for group in groups.into_values().filter(|m| m.len() > 1) {
            // In the list's order: the first file gives the stack its place.
            let first = group[0].1;
            let mut members: Vec<u32> = group.iter().map(|&(_, i)| i).collect();
            members.sort_by_key(|&m| std::cmp::Reverse(self.core.listing.item(m as usize).modified));
            let front = members[0];
            for &(pos, m) in &group {
                self.views.plat.stack_of.insert(m, front);
                self.views.plat.stack_pos.insert(m, pos);
            }
            self.views.plat.stack_first.insert(front, first);
            self.views.plat.stacks.insert(front, members);
        }
        if self.views.plat.fanned.is_some_and(|f| !self.views.plat.stacks.contains_key(&f)) {
            self.views.plat.fanned = None;
        }
    }

    /// The files item `item` stands for in the level: a stack's (front file first), else itself.
    pub(super) fn plat_members(&self, item: u32) -> Vec<u32> {
        match self.views.plat.stack_of.get(&item) {
            Some(front) if self.views.plat.fanned != Some(*front) => self.views.plat.stacks[front].clone(),
            _ => vec![item],
        }
    }

    /// The bytes of all files item `item` stands for.
    pub(super) fn plat_stack_bytes(&self, item: u32) -> u64 {
        self.plat_members(item).iter().map(|&m| self.core.listing.item(m as usize).size).sum()
    }

    /// Whether `item` is the front file of a stack that is not fanned out.
    pub(super) fn plat_is_stack(&self, item: u32) -> bool {
        self.views.plat.stacks.contains_key(&item) && self.views.plat.fanned != Some(item)
    }

    /// Fans the stack of front file `front` out (the one fanned before gathers again).
    pub(super) fn plat_fan_out(&mut self, front: u32, cx: &gpui::App) {
        self.views.plat.fanned = Some(front);
        self.views.plat.built = None;
        self.plat_sync(cx);
    }

    /// Gathers the fanned stack again once the character is a slot away from its files.
    pub(super) fn plat_gather(&mut self, cx: &gpui::App) {
        let Some((x0, x1)) = self.plat_fanned_range() else { return };
        let x = self.views.plat.body.x;
        if x < x0 - FILE_W * tp::GATHER_SLOTS || x > x1 + FILE_W * tp::GATHER_SLOTS {
            self.views.plat.fanned = None;
            self.views.plat.built = None;
            self.plat_sync(cx);
        }
    }

    /// The slots of the fanned-out stack's files (tiles).
    pub(super) fn plat_fanned_range(&self) -> Option<(f32, f32)> {
        let objects = &self.views.plat.level.objects;
        let first = objects.iter().find(|o| o.fanned)?;
        let last = objects.iter().rfind(|o| o.fanned)?;
        Some((first.x0, last.x1))
    }

    /// Toggles the files of item `item` (all of a stack's) in the selection: all join unless all were in it.
    pub(super) fn plat_toggle(&mut self, item: u32) {
        let members = self.plat_members(item);
        let all = members.iter().all(|&m| self.core.sel.is_selected(m));
        for m in members {
            if all == self.core.sel.is_selected(m) {
                self.core.sel.toggle(m);
            }
        }
        self.core.sel.cursor = Some(item);
    }

    /// Whether every file of item `item` is selected (a stack's flag shows then).
    pub(super) fn plat_all_selected(&self, item: u32) -> bool {
        match self.views.plat.stacks.get(&item) {
            Some(members) if self.views.plat.fanned != Some(item) => {
                members.iter().all(|&m| self.core.sel.is_selected(m))
            }
            _ => self.core.sel.is_selected(item),
        }
    }
}
