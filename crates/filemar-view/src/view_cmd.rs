//! A view's own command as the views name it: a stable id and a small argument (a direction, a date kind). The
//! window's command table maps its commands onto these ids, so no view names the app's command type.

use crate::view_submenu::ViewSubmenu;
use filemar_core::keys::KeyboardShortcut;
use filemar_core::shortcuts::CommandId;
use filemar_core::step::Step;
use filemar_fs::transfer::TransferMode;

/// A view's command: `id` names it ("fsn_prune"), `arg` tells variants of one command apart (0 when it has none).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ViewCmd {
    pub id: &'static str,
    pub arg: u8,
}

impl ViewCmd {
    pub const fn new(id: &'static str) -> Self {
        Self { id, arg: 0 }
    }

    /// The same command with argument `arg`.
    pub const fn with(self, arg: u8) -> Self {
        Self { id: self.id, arg }
    }

    /// Whether this is command `other`, whatever its argument.
    pub fn is(self, other: ViewCmd) -> bool {
        self.id == other.id
    }

    /// The same command going `step` (a next or previous match): argument 1 for [`Step::Next`], 0 for
    /// [`Step::Previous`].
    pub const fn toward(self, step: Step) -> Self {
        self.with(match step {
            Step::Previous => 0,
            Step::Next => 1,
        })
    }

    /// The step a command made by [`Self::toward`] goes.
    pub fn step(self) -> Step {
        if self.arg == 0 { Step::Previous } else { Step::Next }
    }

    /// The same command copying or moving (a drop): argument 1 for [`TransferMode::Move`], 0 for
    /// [`TransferMode::Copy`].
    pub const fn transferring(self, mode: TransferMode) -> Self {
        self.with(match mode {
            TransferMode::Copy => 0,
            TransferMode::Move => 1,
        })
    }

    /// The transfer a command made by [`Self::transferring`] asks for.
    pub fn transfer(self) -> TransferMode {
        if self.arg == 0 { TransferMode::Copy } else { TransferMode::Move }
    }
}

/// The window's Undo, which a view names for its shortcut.
pub const UNDO: ViewCmd = ViewCmd::new("undo");

/// A setting a command flips (the window flips it and shows its check mark).
#[derive(Clone, Copy)]
pub struct SettingToggle {
    pub get: fn(&filemar_core::settings::Settings) -> bool,
    pub flip: fn(&mut filemar_core::settings::Settings),
}

/// What running a view's command does.
#[derive(Clone, Copy)]
pub enum CmdKind {
    /// The view runs it.
    Action,
    /// The view runs it and says whether it is on (a check mark, also off while another view is shown).
    Check,
    /// It flips a setting (the window does it); the view says whether it applies.
    Toggle(SettingToggle),
}

/// Where a view's command appears in the list's context menus, besides the View menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ContextSlot {
    /// The menu of selected items, with the open commands.
    Items,
    /// The menu of what a view picked apart from the selection.
    Picked,
    /// The menu of the list's background, with the view's look (sort, group by).
    Look,
    /// The menu of the list's background, with paste.
    Paste,
}

/// One of a view's commands as the View menu, the palette, the keymap and the context menus show it.
#[derive(Clone)]
pub struct ViewCmdSpec {
    pub cmd: ViewCmd,
    /// The command's id in the settings (stable: the user's shortcuts are stored under it).
    pub key: CommandId,
    /// Its name, a message id.
    pub label: &'static str,
    /// The View menu's submenu it stands in, if any.
    pub submenu: Option<ViewSubmenu>,
    pub shortcut: Option<KeyboardShortcut>,
    /// Second shortcuts that reach it while its own is the default and it can run (F3 for the next match).
    pub aliases: &'static [KeyboardShortcut],
    pub kind: CmdKind,
    /// It works on the list's items, so its key never reaches the list while another pane has the keyboard.
    pub on_items: bool,
    /// The context menus it appears in.
    pub context: &'static [ContextSlot],
}

impl ViewCmdSpec {
    /// An action of the view without shortcut, submenu or context menu place; `key` is its id in the settings
    /// ([`CommandId::new`]).
    pub const fn new(cmd: ViewCmd, key: &'static str, label: &'static str) -> Self {
        Self {
            cmd,
            key: CommandId::new(key),
            label,
            submenu: None,
            shortcut: None,
            aliases: &[],
            kind: CmdKind::Action,
            on_items: false,
            context: &[],
        }
    }

    pub const fn shortcut(mut self, shortcut: KeyboardShortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub const fn aliases(mut self, aliases: &'static [KeyboardShortcut]) -> Self {
        self.aliases = aliases;
        self
    }

    pub const fn submenu(mut self, submenu: ViewSubmenu) -> Self {
        self.submenu = Some(submenu);
        self
    }

    pub const fn check(mut self) -> Self {
        self.kind = CmdKind::Check;
        self
    }

    pub const fn toggles(mut self, toggle: SettingToggle) -> Self {
        self.kind = CmdKind::Toggle(toggle);
        self
    }

    pub const fn on_items(mut self) -> Self {
        self.on_items = true;
        self
    }

    pub const fn context(mut self, slots: &'static [ContextSlot]) -> Self {
        self.context = slots;
        self
    }
}

/// The [`SettingToggle`] of the field `$field` of a view's section `$section` (a
/// `filemar_core::view_sections::Section`): a bool, `setting_toggle!(PREFS, cleanup)`, or a two-way value with a
/// `flipped()` method that is on at one of its values, `setting_toggle!(PREFS, orientation is Orientation::Vertical)`.
#[macro_export]
macro_rules! setting_toggle {
    ($section:path, $field:ident) => {
        $crate::view_cmd::SettingToggle {
            get: |s| $section.get(&s.views).$field,
            flip: |s| _ = $section.change(&mut s.views, |p| p.$field = !p.$field),
        }
    };
    ($section:path, $field:ident is $on:expr) => {
        $crate::view_cmd::SettingToggle {
            get: |s| $section.get(&s.views).$field == $on,
            flip: |s| _ = $section.change(&mut s.views, |p| p.$field = p.$field.flipped()),
        }
    };
}
