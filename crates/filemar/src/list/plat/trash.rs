//! Throwing files away in the platformer view, from anywhere in the level: the backpack's files (else the selection,
//! else what the character stands at) go to the system trash as an undoable job, never deleted for good; the
//! window's Delete command does the same here. A worker first asks the platform whether the trash takes them and
//! counts them (core `plat::discard`); many files or much data are asked about first, and where the trash cannot
//! take them (a server, an archive, a drive without a trash, more than the trash holds) nothing happens and a
//! message points to the classic view.

use super::super::receive::Async;
use super::super::{FileList, ListEvent};
use super::Plat;
use crate::commands::Cmd;
use crate::list::view_cx::{ViewMut, ViewRead};
use filemar_core::settings::ViewMode;
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_scenes::plat::{self, Measured};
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

impl Plat {
    /// The throw-away key and command: the backpack's files, else the selection, else the item stood at.
    pub(in crate::list) fn discard(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        if !self.pack.carried.is_empty() {
            let paths = self.pack.carried.clone();
            let from_archive = self.pack.from_read_only;
            return self.throw_away(vcx, paths, true, from_archive, cx);
        }
        let mut items: Vec<ItemIx> = vcx.core.sel().in_order(vcx.core.shown().view()).collect();
        if items.is_empty() {
            items = self.focus_item(&vcx.read()).map(|i| self.members(&vcx.read(), i)).unwrap_or_default();
        }
        let paths = items.iter().map(|&i| vcx.item_path(i)).collect();
        let from_archive = !vcx.core.place().kind().items_removable();
        self.throw_away(vcx, paths, false, from_archive, cx);
    }

    /// Whether the view has something to throw away.
    pub(in crate::list) fn can_discard(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Platformer
            && (!self.pack.carried.is_empty() || vcx.core.sel().count() > 0 || self.focus_item(vcx).is_some())
    }

    /// Throws `paths` away once a worker checked them (`from_archive`: some lie in a folder nothing can be removed
    /// from).
    fn throw_away(
        &mut self,
        vcx: &mut ViewMut<'_>,
        paths: Vec<PathBuf>,
        from_backpack: bool,
        from_archive: bool,
        cx: &mut Context<FileList>,
    ) {
        if paths.is_empty() {
            self.toast(t("plat.nothing_to_throw_away").to_owned(), cx);
            return cx.notify();
        }
        let elsewhere = |p: &PathBuf| {
            let kind = crate::archive::kind_of(p);
            kind.is_remote() || kind.is_virtual()
        };
        if from_archive || paths.iter().any(elsewhere) {
            self.toast(t("plat.no_trash_here").to_owned(), cx);
            return cx.notify();
        }
        if let Some(old) = self.pack.discarding.replace(Control::new()) {
            old.cancel();
        }
        let control = self.pack.discarding.clone().unwrap_or_default();
        let (send, platform) = (vcx.core.link().sender(), filemar_platform::current());
        let _ = crate::worker::start("plat-trash", move || {
            let room = plat::discard_room(&paths, |p| {
                crate::archive::local_path(p).and_then(|p| platform.trash_bin().trash_room(&p))
            });
            let measured = room.map_or_else(Measured::default, |r| plat::measure_discard(&paths, r, &control));
            if !control.is_cancelled() {
                send(Async::PlatTrash(Box::new(Checked { paths, room, measured, from_backpack })));
            }
        });
    }

    /// The worker's answer: the files go to the trash (after a question for many), or a message says why not.
    pub(in crate::list) fn trash_checked(&mut self, c: Checked, cx: &mut Context<FileList>) {
        self.pack.discarding = None;
        let fits = c.room.is_some_and(|room| c.measured.bytes <= room);
        if !fits {
            let text = if c.room.is_none() { t("plat.no_trash_here") } else { t("plat.too_large_for_trash") };
            self.toast(text.to_owned(), cx);
            return cx.notify();
        }
        if c.from_backpack {
            self.pack.carried.retain(|p| !c.paths.contains(p));
            if self.pack.carried.is_empty() {
                self.pack.from_read_only = false;
            }
        }
        let n = c.paths.len();
        let ask = c.measured.ask().then_some(c.measured);
        cx.emit(ListEvent::Trash { paths: c.paths, ask });
        if ask.is_none() {
            let done = tn!("plat.thrown_away", n, n);
            let text = match crate::commands::keymap::shortcut_label(Cmd::Undo, cx) {
                Some(keys) => format!("{done}  ·  {}", tf!("plat.undo_with", keys)),
                None => done,
            };
            self.toast(text, cx);
        }
        self.player.pose = Some((crate::anim::now(), false));
        cx.notify();
    }
}
