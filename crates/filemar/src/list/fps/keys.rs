//! Keys in the first-person view, from the settings' bindings (the arrow keys walk and turn as well): walking and
//! turning last while held (Shift runs), the other actions happen once per press, the number keys 1 to 4 pick a
//! weapon unless an action is bound to them. Keys with Ctrl or Alt and unbound
//! keys go on to the window, so its commands (Enter opens the selection, F2 renames, Delete, Ctrl+C, …) work here
//! as in every view. An open panel takes the keys first.

use super::super::FileList;
use super::Fps;
use super::paint::keys_bit;
use super::{Overlay, panels};
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use filemar_core::settings::ViewMode;
use filemar_scenes::fps::Action;
use filemar_scenes::fps::Weapon;
use gpui::{Context, KeyDownEvent, Keystroke, Window};

impl Fps {
    /// A key went down; returns whether the view took it.
    pub(in crate::list) fn key_pressed(
        &mut self,
        vcx: &mut ViewMut<'_>,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<FileList>,
    ) -> bool {
        let ks = &e.keystroke;
        if !matches!(self.screen.overlay, Overlay::None) {
            return self.panel_key(vcx, ks, window, cx);
        }
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return false;
        }
        let Some(action) = Shared::get(cx).settings().fps.keys.action(&ks.key) else {
            // The number keys pick a weapon unless an action is bound to them.
            let Some(w) = Weapon::of_key(&ks.key) else { return false };
            self.take_weapon(w, cx);
            return true;
        };
        if action.held() {
            self.steer.held |= keys_bit(action);
            cx.notify();
            return true;
        }
        if e.is_held {
            return true;
        }
        match action {
            Action::Use => self.use_aimed(vcx, cx),
            Action::Fire => self.fire_weapon(vcx, m.shift, cx),
            Action::PickUp => self.pick_up(vcx, m.shift, cx),
            Action::Automap => self.open(vcx, Overlay::Automap, cx),
            Action::Inventory => self.open(vcx, Overlay::Inventory, cx),
            Action::Find => self.open(vcx, Overlay::List(panels::Finder::new(panels::Kind::Find)), cx),
            Action::Teleport => self.open(vcx, Overlay::List(panels::Finder::new(panels::Kind::Teleport)), cx),
            Action::Parent => self.parent(vcx, cx),
            Action::Leave => self.leave(vcx, window),
            _ => {}
        }
        true
    }

    pub(in crate::list) fn key_released(&mut self, ks: &Keystroke, cx: &mut Context<FileList>) {
        if let Some(action) = Shared::get(cx).settings().fps.keys.action(&ks.key)
            && action.held()
        {
            self.steer.held &= !keys_bit(action);
        }
    }

    /// Opens a panel over the world (the pointer goes free); the same panel again closes it.
    pub(super) fn open(&mut self, vcx: &mut ViewMut<'_>, overlay: Overlay, cx: &mut Context<FileList>) {
        let same = std::mem::discriminant(&overlay) == std::mem::discriminant(&self.screen.overlay)
            && !matches!(overlay, Overlay::List(_));
        // The next frame frees the pointer (a panel is used with it).
        self.steer.held = 0;
        self.screen.overlay = if same { Overlay::None } else { overlay };
        self.refresh_list(vcx, cx);
        cx.notify();
    }

    /// The commands of the view (menu bar, palette, context menu).
    pub(in crate::list) fn show_automap(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::Automap, cx);
    }

    pub(in crate::list) fn show_inventory(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::Inventory, cx);
    }

    pub(in crate::list) fn show_find(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::List(panels::Finder::new(panels::Kind::Find)), cx);
    }

    pub(in crate::list) fn show_teleporters(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.open(vcx, Overlay::List(panels::Finder::new(panels::Kind::Teleport)), cx);
    }

    pub(in crate::list) fn pick_up_selection(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        self.take_selection(vcx, cx);
        cx.notify();
    }

    pub(in crate::list) fn drop_here(&mut self, vcx: &mut ViewMut<'_>, moving: bool, cx: &mut Context<FileList>) {
        self.drop(vcx, moving, cx);
    }

    pub(in crate::list) fn let_go(&mut self, cx: &mut Context<FileList>) {
        self.empty_inventory(cx);
    }

    /// Whether the view carries files (the inventory is not empty).
    pub(in crate::list) fn carries(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Fps && !self.pack.inventory.is_empty()
    }

    /// Whether the view has something to pick up (a selection or an aimed item).
    pub(in crate::list) fn can_pick_up(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == ViewMode::Fps && (vcx.core.sel().count() > 0 || self.aimed_item(vcx).is_some())
    }
}
