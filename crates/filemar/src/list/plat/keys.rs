//! Keys in the platformer view, from the settings' bindings (the arrow keys move as well, Up enters the house in
//! front, Shift runs): moving and jumping last while held, the other actions happen once per press. A
//! letter no action is bound to starts type-ahead: the character warps to the first item whose name starts with
//! what was typed, and further letters within a second continue the name. Keys with Ctrl or Alt and unbound keys
//! go on to the window, so its commands (Enter opens the selection, F2 renames, Delete, Ctrl+C, …) work here as in
//! every view. An open panel takes the keys first.

use super::super::FileList;
use super::Plat;
use super::act::keys_bit;
use super::{Overlay, panels};
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::plat as tp;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemIx;
use filemar_i18n::tf;
use filemar_scenes::plat::Action;
use gpui::{Context, KeyDownEvent, Keystroke};

impl Plat {
    /// A key went down; returns whether the view took it.
    pub(in crate::list) fn key_pressed(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &KeyDownEvent,
        cx: &mut Context<FileList>,
    ) -> bool {
        let ks = &e.keystroke;
        // A reload since the last frame: the level is rebuilt before a key acts on an item.
        self.sync(vcx, cx);
        if !matches!(self.screen.overlay, Overlay::None) {
            return self.panel_key(vcx, ks, cx);
        }
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return false;
        }
        let text = ks.key_char.as_deref().filter(|t| !t.is_empty() && !t.chars().any(char::is_control));
        let now = crate::anim::now();
        let typing = !self.player.typed.0.is_empty() && now - self.player.typed.1 < tp::TYPE_AHEAD;
        if typing && let Some(text) = text {
            self.kind(vcx, text, cx);
            return true;
        }
        let Some(action) = Shared::get(cx).settings().plat.keys.action(&ks.key) else {
            let Some(text) = text.filter(|t| t.chars().all(|c| c.is_alphanumeric())) else { return false };
            self.kind(vcx, text, cx);
            return true;
        };
        if action.held() {
            self.player.held |= keys_bit(action);
            if !e.is_held {
                self.player.pressed |= keys_bit(action);
            }
            self.screen.moved_once = true;
            self.player.last = None;
            cx.notify();
            return true;
        }
        if e.is_held || self.camera.transition.is_some() {
            return true;
        }
        match action {
            Action::Interact => self.interact(vcx, cx),
            Action::Enter => self.enter(vcx, cx),
            Action::Tag => self.tag(vcx, cx),
            Action::PickUp => self.pick_up(vcx, m.shift, cx),
            Action::Drop => self.drop(vcx, m.shift, cx),
            Action::Discard => self.discard(vcx, cx),
            Action::Map => self.open(vcx, Overlay::Map, cx),
            Action::Overview => self.open(vcx, Overlay::Overview, cx),
            Action::Backpack => self.open(vcx, Overlay::Backpack, cx),
            Action::Find => self.open(vcx, Overlay::List(panels::Finder::new(panels::Kind::Find)), cx),
            Action::Travel => self.open(vcx, Overlay::List(panels::Finder::new(panels::Kind::Travel)), cx),
            Action::Parent => self.parent(vcx, cx),
            Action::Leave => self.leave(vcx),
            Action::Left | Action::Right | Action::Jump => {}
        }
        true
    }

    pub(in crate::list) fn key_released(&mut self, ks: &Keystroke, cx: &mut Context<FileList>) {
        if let Some(action) = Shared::get(cx).settings().plat.keys.action(&ks.key)
            && action.held()
        {
            self.player.held &= !keys_bit(action);
        }
    }

    /// Type-ahead: adds `text` to the typed name and warps to the first item starting with it (else containing it).
    fn kind(&mut self, vcx: &mut ViewMut<'_>, text: &str, cx: &mut Context<FileList>) {
        let now = crate::anim::now();
        if now - self.player.typed.1 >= tp::TYPE_AHEAD {
            self.player.typed.0.clear();
        }
        self.player.typed.0.push_str(&text.to_lowercase());
        self.player.typed.1 = now;
        let typed = self.player.typed.0.clone();
        let lower = |i: ItemIx| vcx.core.listing().lower(i);
        let hit = vcx.core.shown().view().iter().copied().find(|&i| lower(i).starts_with(&typed));
        let hit = hit.or_else(|| vcx.core.shown().view().iter().copied().find(|&i| lower(i).contains(&typed)));
        match hit {
            Some(item) => {
                self.warp_to(vcx, item, cx);
                self.toast(tf!("plat.typed", typed), cx);
            }
            None => self.toast(tf!("plat.typed_none", typed), cx),
        }
        cx.notify();
    }

    /// Opens a panel over the level; the same panel again closes it.
    pub(super) fn open(&mut self, vcx: &mut ViewMut<'_>, overlay: Overlay, cx: &mut Context<FileList>) {
        let same = std::mem::discriminant(&overlay) == std::mem::discriminant(&self.screen.overlay)
            && !matches!(overlay, Overlay::List(_));
        (self.player.held, self.player.pressed) = (0, 0);
        self.screen.overlay = if same { Overlay::None } else { overlay };
        self.refresh_list(vcx, cx);
        cx.notify();
    }

    /// The commands of the view (menu bar, palette, context menu).
    pub(in crate::list) fn show_map(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::Map, cx);
    }

    pub(in crate::list) fn show_overview(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::Overview, cx);
    }

    pub(in crate::list) fn show_backpack(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::Backpack, cx);
    }

    pub(in crate::list) fn show_find(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::List(panels::Finder::new(panels::Kind::Find)), cx);
    }

    pub(in crate::list) fn show_travel(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::List(panels::Finder::new(panels::Kind::Travel)), cx);
    }

    pub(in crate::list) fn pick_up_selection(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.take_selection(vcx, cx);
        cx.notify();
    }

    pub(in crate::list) fn drop_here(&mut self, vcx: &mut ViewMut<'_>, moving: bool, cx: &mut Context<FileList>) {
        self.drop(vcx, moving, cx);
    }

    pub(in crate::list) fn let_go(&mut self, cx: &mut Context<FileList>) {
        self.empty_backpack(cx);
    }

    /// Whether the view carries files (the backpack is not empty).
    pub(in crate::list) fn carries(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Platformer && !self.pack.carried.is_empty()
    }

    /// Whether the view has something to pick up (a selection or the item the character stands at).
    pub(in crate::list) fn can_pick_up(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Platformer && (vcx.core.sel().count() > 0 || self.focus_item(vcx).is_some())
    }
}
