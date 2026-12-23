//! Keys in the platformer view, from the settings' bindings (the arrow keys move as well, Up and Down
//! take the lift, Down elsewhere drops through the floor, Enter uses what the character stands at, Shift runs, Ctrl+← and Ctrl+→ go to the previous and next item,
//! Ctrl+↑ and Ctrl+↓ to the nearest one a storey up or down): moving and jumping last while held, the other actions happen
//! once per press. A letter no action is bound to starts type-ahead: the character warps to the first item whose
//! name starts with what was typed, and further letters within a second continue the name. Keys with Ctrl or Alt
//! and unbound keys go on to the window, so its commands (F2 renames, Delete, Ctrl+C, …) work here as in every
//! view. An open panel takes the keys first.

use super::act::Act;
use super::{Overlay, Plat};
use crate::model::{Action, Climb, Facing};
use filemar_core::keys::Key;
use filemar_fs::transfer::TransferMode;
use filemar_i18n::tf;
use filemar_ui_base::keys::Pressed;
use filemar_view::explore::keys::ExploreAction;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_parts::{Finder, Source};
use gpui::App;
use gpui::{KeyDownEvent, Modifiers};

/// How the backpack is emptied with modifiers `m` held: a copy, with Shift a move.
pub(super) fn drop_mode(m: Modifiers) -> TransferMode {
    if m.shift { TransferMode::Move } else { TransferMode::Copy }
}

impl Plat {
    /// A key went down; returns whether the view took it.
    pub(crate) fn key_pressed(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, cx: &mut App) -> bool {
        let ks = &e.keystroke;
        // A reload since the last frame: the level is rebuilt before a key acts on an item.
        self.sync(vcx);
        if !matches!(self.screen.overlay, Overlay::None) {
            let Some(act) = self.screen.panel_key(&vcx.read(), ks, &self.prefs, cx) else { return false };
            self.act(vcx, act, cx);
            vcx.notify();
            return true;
        }
        let m = ks.modifiers;
        let goes = match Key::of(ks) {
            Some(Key::ArrowLeft) => Some(Act::Dash(Facing::Left)),
            Some(Key::ArrowRight) => Some(Act::Dash(Facing::Right)),
            Some(Key::ArrowUp) => Some(Act::Storey(Climb::Up)),
            Some(Key::ArrowDown) => Some(Act::Storey(Climb::Down)),
            _ => None,
        };
        if let Some(act) = goes.filter(|_| (m.control || m.platform) && !m.alt && !m.shift) {
            self.act(vcx, act, cx);
            return true;
        }
        if m.control || m.platform || m.alt {
            return false;
        }
        let text = ks.key_char.as_deref().filter(|t| !t.is_empty() && !t.chars().any(char::is_control));
        let typing = self.player.typing(filemar_ui_base::anim::now());
        let action = Key::of(ks).and_then(|key| self.prefs.own.keys.action(key));
        let typed = match (typing, text, action) {
            (true, Some(text), _) => Some(text),
            (false, _, None) => match text.filter(|t| t.chars().all(|c| c.is_alphanumeric())) {
                Some(text) => Some(text),
                None => return false,
            },
            _ => None,
        };
        if let Some(text) = typed {
            // Type-ahead: warps to the first item whose name starts with what was typed (else contains it).
            let (typed, hit) = self.player.type_ahead(&vcx.read(), text);
            match hit {
                Some(item) => {
                    self.act(vcx, Act::WarpTo(item), cx);
                    self.screen.toast(vcx, tf!("plat.typed", typed));
                }
                None => self.screen.toast(vcx, tf!("plat.typed_none", typed)),
            }
            vcx.notify();
            return true;
        }
        let Some(action) = action else { return false };
        if action.held() {
            self.player.hold(action, e.is_held);
            self.screen.moved_once = true;
            vcx.notify();
            return true;
        }
        if e.is_held || self.camera.transition.is_some() {
            return true;
        }
        let act = match action {
            Action::Interact => Act::Interact,
            Action::Tag => Act::Tag,
            Action::Turn => Act::Turn,
            Action::PickUp => Act::PickUp(drop_mode(m)),
            Action::Drop => Act::Drop(drop_mode(m)),
            Action::Discard => Act::Discard,
            Action::Map => Act::Open(Overlay::Map(Default::default())),
            Action::Overview => Act::Open(Overlay::Overview),
            Action::Backpack => Act::Open(Overlay::Backpack),
            Action::Help => Act::Open(Overlay::Keys),
            Action::Find => Act::Open(Overlay::List(Finder::new(Source::Items))),
            Action::Travel => Act::Open(Overlay::List(Finder::new(Source::Places))),
            Action::Parent => Act::Parent,
            Action::Leave => Act::Leave,
            Action::Left | Action::Right | Action::Jump | Action::Up | Action::Down => Act::None,
        };
        self.act(vcx, act, cx);
        true
    }
}
