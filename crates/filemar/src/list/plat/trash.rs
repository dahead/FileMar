//! Throwing files away in the platformer view, from anywhere in the level: the backpack's files (else the selection,
//! else what the character stands at) go to the system trash as an undoable job, never deleted for good; the
//! window's Delete command does the same here. A worker first asks the platform whether the trash takes them and
//! counts them (core `plat::discard`); many files or much data are asked about first, and where the trash cannot
//! take them (a server, an archive, a drive without a trash, more than the trash holds) nothing happens and a
//! message points to the classic view.

use super::super::receive::Async;
use super::super::{FileList, ListEvent};
use crate::commands::{Cmd, Command};
use filemar_core::control::Control;
use filemar_core::i18n::t;
use filemar_core::plat::discard::{self, Measured};
use filemar_core::{tf, tn};
use gpui::Context;
use std::path::PathBuf;

/// What the worker found out about files to throw away.
pub(in crate::list) struct Checked {
    paths: Vec<PathBuf>,
    /// The least room the trash has for them (`None`: one cannot go to the trash).
    room: Option<u64>,
    measured: Measured,
    from_backpack: bool,
}

impl FileList {
    /// The throw-away key and command: the backpack's files, else the selection, else the item stood at.
    pub fn plat_discard(&mut self, cx: &mut Context<Self>) {
        if !self.views.plat.backpack.is_empty() {
            let paths = self.views.plat.backpack.clone();
            let from_archive = self.views.plat.from_read_only;
            return self.plat_throw_away(paths, true, from_archive, cx);
        }
        let mut items: Vec<u32> = self.core.sel.in_order(&self.core.view).collect();
        if items.is_empty() {
            items = self.plat_focus_item().map(|i| self.plat_members(i)).unwrap_or_default();
        }
        let paths = items.iter().map(|&i| self.item_path(i as usize)).collect();
        let from_archive = !self.items_removable();
        self.plat_throw_away(paths, false, from_archive, cx);
    }

    /// Whether the view has something to throw away.
    pub fn plat_can_discard(&self) -> bool {
        self.is_plat()
            && (!self.views.plat.backpack.is_empty() || self.core.sel.count() > 0 || self.plat_focus_item().is_some())
    }

    /// Throws `paths` away once a worker checked them (`from_archive`: some lie in a folder nothing can be removed
    /// from).
    fn plat_throw_away(
        &mut self,
        paths: Vec<PathBuf>,
        from_backpack: bool,
        from_archive: bool,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            self.plat_toast(t("plat.nothing_to_throw_away").to_owned(), cx);
            return cx.notify();
        }
        let virtual_path = |p: &PathBuf| filemar_core::virtual_folder::is_virtual(p);
        if from_archive || paths.iter().any(|p| filemar_core::remote::is_remote(p) || virtual_path(p)) {
            self.plat_toast(t("plat.no_trash_here").to_owned(), cx);
            return cx.notify();
        }
        if let Some(old) = self.views.plat.discarding.replace(Control::new()) {
            old.cancel();
        }
        let control = self.views.plat.discarding.clone().unwrap_or_default();
        let (send, platform) = (self.sender(), self.core.platform);
        let _ = std::thread::Builder::new().name("plat-trash".into()).spawn(move || {
            let room = discard::room(&paths, |p| platform.trash_room(p));
            let measured = room.map_or_else(Measured::default, |r| discard::measure(&paths, r, &control));
            if !control.is_cancelled() {
                send(Async::PlatTrash(Box::new(Checked { paths, room, measured, from_backpack })));
            }
        });
    }

    /// The worker's answer: the files go to the trash (after a question for many), or a message says why not.
    pub(in crate::list) fn plat_trash_checked(&mut self, c: Checked, cx: &mut Context<Self>) {
        self.views.plat.discarding = None;
        let fits = c.room.is_some_and(|room| c.measured.bytes <= room);
        if !fits {
            let text = if c.room.is_none() { t("plat.no_trash_here") } else { t("plat.too_large_for_trash") };
            self.plat_toast(text.to_owned(), cx);
            return cx.notify();
        }
        if c.from_backpack {
            self.views.plat.backpack.retain(|p| !c.paths.contains(p));
            if self.views.plat.backpack.is_empty() {
                self.views.plat.from_read_only = false;
            }
        }
        let n = c.paths.len();
        let ask = c.measured.ask().then_some(c.measured);
        cx.emit(ListEvent::Trash { paths: c.paths, ask });
        if ask.is_none() {
            let done = tn!("plat.thrown_away", n, n);
            let text = match Command::get(Cmd::Undo).shortcut_label() {
                Some(keys) => format!("{done}  ·  {}", tf!("plat.undo_with", keys)),
                None => done,
            };
            self.plat_toast(text, cx);
        }
        self.views.plat.pose = Some((crate::anim::now(), false));
        cx.notify();
    }
}
