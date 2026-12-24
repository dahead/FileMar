//! The shortcut recorder of the keyboard shortcuts page: which command records its keys, the shortcut another command
//! already has (taken over or kept), and why the last keys were refused.

use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command, FixedKey, keymap};

use filemar_core::keys::{Key, KeyboardShortcut};
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_ui_base::keys::{Pressed, keyboard};
use gpui::{App, Keystroke};

/// A shortcut recorded for `cmd` that `other` has.
#[derive(Clone, Copy)]
pub(crate) struct Conflict {
    pub(crate) cmd: Cmd,
    pub(crate) shortcut: KeyboardShortcut,
    pub(crate) other: Cmd,
}

/// Why recorded keys were not given to a command.
#[derive(Clone, Copy)]
pub(crate) enum Refusal {
    /// A letter or digit without a modifier of shortcuts: such keys type text.
    TypingKey,
    /// Keys the window keeps for itself.
    Fixed(FixedKey),
}

/// Keys recorded for `cmd` and refused.
#[derive(Clone, Copy)]
pub(crate) struct Refused {
    pub(crate) cmd: Cmd,
    pub(crate) shortcut: KeyboardShortcut,
    pub(crate) why: Refusal,
}

#[derive(Default)]
pub(crate) struct Editor {
    recording: Option<Cmd>,
    conflict: Option<Conflict>,
    /// Why the last recorded keys were refused.
    refused: Option<Refused>,
}

impl Editor {
    pub(crate) fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Whether `cmd` records its keys.
    pub(crate) fn records(&self, cmd: Cmd) -> bool {
        self.recording == Some(cmd)
    }

    /// The conflict of `cmd`'s recorded shortcut.
    pub(crate) fn conflict_of(&self, cmd: Cmd) -> Option<Conflict> {
        self.conflict.filter(|c| c.cmd == cmd)
    }

    /// Why the keys last recorded for `cmd` were refused.
    pub(crate) fn refused_for(&self, cmd: Cmd) -> Option<Refused> {
        self.refused.filter(|r| r.cmd == cmd)
    }

    /// `cmd` records its keys (`None`: none does); a conflict and a refusal shown go.
    pub(crate) fn record(&mut self, cmd: Option<Cmd>) {
        self.recording = cmd;
        self.conflict = None;
        self.refused = None;
    }

    /// The conflict shown is kept as it is (the shortcut stays with the other command).
    pub(crate) fn clear_conflict(&mut self) {
        self.conflict = None;
    }

    /// The conflict's command takes the shortcut over from the other one.
    pub(crate) fn take_over(&mut self, conflict: Conflict, cx: &mut App) {
        assign(cx, conflict.other, None);
        assign(cx, conflict.cmd, Some(conflict.shortcut));
        self.conflict = None;
    }

    /// Takes a key press while recording; returns true when it ended the recording.
    pub(crate) fn capture(&mut self, ks: &Keystroke, cx: &mut App) -> bool {
        let Some(cmd) = self.recording else { return false };
        if Key::of(ks) == Some(Key::Escape) && !ks.modifiers.modified() {
            self.recording = None;
            return true;
        }
        // Keys commands never use (and the Windows key) keep the recorder waiting.
        let Some(shortcut) = KeyboardShortcut::of(ks) else { return false };
        self.recording = None;
        if keyboard().types_with(shortcut.modifiers) && shortcut.key.types_text() {
            self.refused = Some(Refused { cmd, shortcut, why: Refusal::TypingKey });
            return true;
        }
        // Keys the window handles before the keymap would never run the command.
        let zoom_in = Cmd::Zoom(ZoomChange::Step(ZoomStep::In));
        if let Some(fixed) = FixedKey::of(shortcut, keymap::keeps_default(zoom_in, cx) && cmd != zoom_in) {
            self.refused = Some(Refused { cmd, shortcut, why: Refusal::Fixed(fixed) });
            return true;
        }
        match keymap::rival(cmd, shortcut, cx) {
            Some(other) => self.conflict = Some(Conflict { cmd, shortcut, other: other.id }),
            None => assign(cx, cmd, Some(shortcut)),
        }
        true
    }

    /// Puts `cmd` back to its default shortcut. When another command uses that shortcut now, it is a conflict, as
    /// when recording it: the user takes it over or keeps it, never two commands on one shortcut.
    pub(crate) fn reset(&mut self, cmd: Cmd, cx: &mut App) {
        self.refused = None;
        self.conflict = None;
        let default = Command::get(cmd).default_shortcut;
        match default.and_then(|shortcut| keymap::rival(cmd, shortcut, cx).map(|other| (shortcut, other.id))) {
            Some((shortcut, other)) => self.conflict = Some(Conflict { cmd, shortcut, other }),
            None => assign(cx, cmd, default),
        }
    }
}

/// Sets the shortcut of `cmd` (`None` = none); a value equal to the default removes the user's entry. Saving applies
/// the keymap, so the next recording already checks against the change.
pub(crate) fn assign(cx: &mut App, cmd: Cmd, shortcut: Option<KeyboardShortcut>) {
    let Some(id) = cmd.command_id() else { return };
    SettingsStore::update(cx, |s| match keymap::binding(cmd, shortcut) {
        Some(binding) => {
            s.shortcuts.insert(id, binding);
        }
        None => {
            s.shortcuts.remove(&id);
        }
    });
}
