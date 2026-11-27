//! Keys in the first-person view, from the settings' bindings (the arrow keys walk and turn as well): walking and
//! turning last while held (Shift runs), the other actions happen once per press, the number keys 1 to 4 pick a
//! weapon unless an action is bound to them. Keys with Ctrl or Alt and unbound
//! keys go on to the window, so its commands (Enter opens the selection, F2 renames, Delete, Ctrl+C, …) work here
//! as in every view. An open panel takes the keys first.

use super::super::FileList;
use super::paint::keys_bit;
use super::{Overlay, panels};
use crate::shared::Shared;
use filemar_core::fps::settings::Action;
use filemar_core::fps::weapon::Weapon;
use gpui::{Context, KeyDownEvent, Keystroke, Window};

impl FileList {
    /// A key went down; returns whether the view took it.
    pub(in crate::list) fn fps_key_down(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &e.keystroke;
        if !matches!(self.views.fps.overlay, Overlay::None) {
            return self.fps_panel_key(ks, window, cx);
        }
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return false;
        }
        let Some(action) = Shared::get(cx).settings.fps.keys.action(&ks.key) else {
            // The number keys pick a weapon unless an action is bound to them.
            let Some(w) = Weapon::of_key(&ks.key) else { return false };
            self.fps_take_weapon(w, cx);
            return true;
        };
        if action.held() {
            self.views.fps.held |= keys_bit(action);
            cx.notify();
            return true;
        }
        if e.is_held {
            return true;
        }
        match action {
            Action::Use => self.fps_use(cx),
            Action::Fire => self.fps_fire_weapon(m.shift, cx),
            Action::PickUp => self.fps_pick_up(m.shift, cx),
            Action::Automap => self.fps_open(Overlay::Automap, cx),
            Action::Inventory => self.fps_open(Overlay::Inventory, cx),
            Action::Find => self.fps_open(Overlay::List(panels::Finder::new(panels::Kind::Find)), cx),
            Action::Teleport => self.fps_open(Overlay::List(panels::Finder::new(panels::Kind::Teleport)), cx),
            Action::Parent => self.fps_parent(cx),
            Action::Leave => self.fps_leave(window, cx),
            _ => {}
        }
        true
    }

    pub(in crate::list) fn fps_key_up(&mut self, ks: &Keystroke, cx: &mut Context<Self>) {
        if let Some(action) = Shared::get(cx).settings.fps.keys.action(&ks.key)
            && action.held()
        {
            self.views.fps.held &= !keys_bit(action);
        }
    }

    /// Opens a panel over the world (the pointer goes free); the same panel again closes it.
    pub(super) fn fps_open(&mut self, overlay: Overlay, cx: &mut Context<Self>) {
        let same = std::mem::discriminant(&overlay) == std::mem::discriminant(&self.views.fps.overlay)
            && !matches!(overlay, Overlay::List(_));
        // The next frame frees the pointer (a panel is used with it).
        self.views.fps.held = 0;
        self.views.fps.overlay = if same { Overlay::None } else { overlay };
        self.fps_refresh_list(cx);
        cx.notify();
    }

    /// The commands of the view (menu bar, palette, context menu).
    pub fn fps_show_automap(&mut self, cx: &mut Context<Self>) {
        self.fps_open(Overlay::Automap, cx);
    }

    pub fn fps_show_inventory(&mut self, cx: &mut Context<Self>) {
        self.fps_open(Overlay::Inventory, cx);
    }

    pub fn fps_show_find(&mut self, cx: &mut Context<Self>) {
        self.fps_open(Overlay::List(panels::Finder::new(panels::Kind::Find)), cx);
    }

    pub fn fps_show_teleporters(&mut self, cx: &mut Context<Self>) {
        self.fps_open(Overlay::List(panels::Finder::new(panels::Kind::Teleport)), cx);
    }

    pub fn fps_pick_up_selection(&mut self, cx: &mut Context<Self>) {
        self.fps_take_selection(cx);
        cx.notify();
    }

    pub fn fps_drop_here(&mut self, moving: bool, cx: &mut Context<Self>) {
        self.fps_drop(moving, cx);
    }

    pub fn fps_let_go(&mut self, cx: &mut Context<Self>) {
        self.fps_empty_inventory(cx);
    }

    /// Whether the view carries files (the inventory is not empty).
    pub fn fps_carries(&self) -> bool {
        self.is_fps() && !self.views.fps.inventory.is_empty()
    }

    /// Whether the view has something to pick up (a selection or an aimed item).
    pub fn fps_can_pick_up(&self) -> bool {
        self.is_fps()
            && (self.core.sel.count() > 0 || self.views.fps.aim.and_then(|t| self.fps_target_item(t)).is_some())
    }
}
