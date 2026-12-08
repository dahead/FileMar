//! Keys in the first-person view, from the settings' bindings (the arrow keys walk and turn as well): walking and
//! turning last while held (Shift runs), the other actions happen once per press, the number keys 1 to 4 pick a
//! weapon unless an action is bound to them. Keys with Ctrl or Alt and unbound
//! keys go on to the window, so its commands (Enter opens the selection, F2 renames, Delete, Ctrl+C, …) work here
//! as in every view. An open panel takes the keys first.

use super::{Fps, Overlay};
use crate::model::Action;
use crate::model::{Task, Weapon};
use filemar_core::keys::Key;
use filemar_ui_base::keys::Pressed;
use filemar_view::explore::keys::ExploreAction;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_parts::{Finder, Source};
use filemar_view::view_roles::{KeyUse, ViewKeys};
use gpui::App;
use gpui::{KeyDownEvent, Keystroke, Window};

impl ViewKeys for Fps {
    /// Every key the room uses is the room's: the list's own keys stay off.
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, window: &mut Window, cx: &mut App) -> KeyUse {
        let ks = &e.keystroke;
        let used = |used: bool| if used { KeyUse::Used } else { KeyUse::Unused };
        if !matches!(self.screen.overlay, Overlay::None) {
            return used(self.panel_key(vcx, ks, cx));
        }
        let m = ks.modifiers;
        if m.control || m.platform || m.alt {
            return KeyUse::Unused;
        }
        let Some(key) = Key::of(ks) else { return KeyUse::Unused };
        let Some(action) = super::PREFS.get(&vcx.host().settings(cx).views).keys.action(key) else {
            // The number keys pick a weapon unless an action is bound to them.
            let Some(w) = Weapon::of_key(key) else { return KeyUse::Unused };
            self.arms.take(vcx, w, &mut self.screen);
            return KeyUse::Used;
        };
        if action.held() {
            self.steer.held.insert(action);
            vcx.notify();
            return KeyUse::Used;
        }
        if e.is_held {
            return KeyUse::Used;
        }
        // Shift alone picks a key's second task (Ctrl and Alt make other shortcuts).
        let task = if m.shift { Task::Second } else { Task::Primary };
        match action {
            Action::Use => self.use_aimed(vcx, cx),
            Action::Fire => self.fire_weapon(vcx, task, cx),
            Action::PickUp => {
                let aimed = self.level.aimed_item(&vcx.read(), self.arms.aim);
                self.pack.pick_up(vcx, aimed, task.drop_mode(), &mut self.screen);
            }
            Action::Automap => self.screen.open(vcx, Overlay::Automap, &mut self.steer.held, cx),
            Action::Inventory => self.screen.open(vcx, Overlay::Inventory, &mut self.steer.held, cx),
            Action::Find => self.screen.open(vcx, Overlay::List(Finder::new(Source::Items)), &mut self.steer.held, cx),
            Action::Teleport => {
                self.screen.open(vcx, Overlay::List(Finder::new(Source::Places)), &mut self.steer.held, cx)
            }
            Action::Parent => self.parent(vcx, cx),
            Action::Leave => self.leave_view(vcx, window),
            // The actions that last while held were taken above.
            Action::Forward
            | Action::Back
            | Action::StrafeLeft
            | Action::StrafeRight
            | Action::TurnLeft
            | Action::TurnRight => {}
        }
        KeyUse::Used
    }

    fn key_up(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke, cx: &mut App) {
        self.steer.release_key(ks, vcx.host().settings(cx));
    }
}
