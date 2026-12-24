//! A view's own commands as the views name them ([`ViewCmd`]): each view owns an enum of its commands, with the
//! argument (a direction, a date kind) in the variant, and declares it with [`view_commands!`]; the commands several
//! views answer are [`SharedCmd`]. The window's command table maps its commands onto these, so no view names the app's
//! command type; the one window command a view names is a [`WindowCmd`].

use crate::view_submenu::ViewSubmenu;
use filemar_core::keys::KeyboardShortcut;
use filemar_core::settings::ViewId;
pub use filemar_core::shortcuts::CommandId;
use filemar_core::step::Step;
use filemar_i18n::tr_mark;

/// A view's command as the window's command table carries it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ViewCmd {
    /// One of a view's own commands, made by the view's command enum ([`view_commands!`]).
    Own(OwnCmd),
    /// A command several views answer.
    Shared(SharedCmd),
}

/// One of a view's own commands: the view and which of its commands. Made and read by [`view_commands!`] only.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct OwnCmd {
    view: ViewId,
    code: u16,
}

impl ViewCmd {
    /// Whether the command can mean something in view `view`: its own ones, and those several views answer.
    pub fn is_for(self, view: ViewId) -> bool {
        match self {
            ViewCmd::Own(own) => own.view == view,
            ViewCmd::Shared(_) => true,
        }
    }
}

impl OwnCmd {
    #[doc(hidden)]
    pub const fn new(view: ViewId, code: u16) -> Self {
        Self { view, code }
    }

    #[doc(hidden)]
    pub fn code_in(self, view: ViewId) -> Option<u16> {
        (self.view == view).then_some(self.code)
    }
}

/// The commands several views answer: the FSN view declares them in its menu, metro answers them too.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SharedCmd {
    /// Hides the chosen branches.
    Prune,
    /// Shows the hidden branches again.
    Unprune,
    /// Goes to the next or previous match of type-ahead.
    Match(Step),
}

impl SharedCmd {
    /// Its declaration, without shortcut or context menu place.
    pub const fn spec(self) -> ViewCmdSpec {
        let (key, label) = match self {
            SharedCmd::Prune => ("FsnPrune", tr_mark!("cmd.fsn_prune")),
            SharedCmd::Unprune => ("FsnUnprune", tr_mark!("cmd.fsn_unprune")),
            SharedCmd::Match(Step::Next) => ("FsnMatch(true)", tr_mark!("cmd.fsn_next_match")),
            SharedCmd::Match(Step::Previous) => ("FsnMatch(false)", tr_mark!("cmd.fsn_previous_match")),
        };
        ViewCmdSpec::new(ViewCmd::Shared(self), CommandId::new(key), label)
    }
}

/// A command of the window a view names (to show its shortcut).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowCmd {
    Undo,
}

/// Declares the view command enum `$ty` as the commands of view `$view`. Each variant, with its argument written out
/// (`[Drop(TransferMode::Move)]`), gets a code that tells it apart at run time, its id in the settings (stable: the
/// user's shortcuts are stored under it) and its name (a message id). Makes `$ty::cmd` (the [`ViewCmd`]), `$ty::of`
/// (back from a [`ViewCmd`]) and `$ty::spec` (its [`ViewCmdSpec`]).
#[macro_export]
macro_rules! view_commands {
    ($ty:ident in $view:path { $([$($variant:tt)+] = $code:literal, $key:literal, $label:expr;)+ }) => {
        impl $ty {
            /// The command as the window carries it.
            pub(crate) const fn cmd(self) -> $crate::view_cmd::ViewCmd {
                let code = match self {
                    $($ty::$($variant)+ => $code,)+
                };
                $crate::view_cmd::ViewCmd::Own($crate::view_cmd::OwnCmd::new($view, code))
            }

            /// The command `cmd` is, if it is one of this view's.
            pub(crate) fn of(cmd: $crate::view_cmd::ViewCmd) -> Option<Self> {
                let $crate::view_cmd::ViewCmd::Own(own) = cmd else { return None };
                match own.code_in($view)? {
                    $($code => Some($ty::$($variant)+),)+
                    _ => None,
                }
            }

            /// Its declaration, without shortcut, submenu or context menu place.
            pub(crate) const fn spec(self) -> $crate::view_cmd::ViewCmdSpec {
                let (key, label) = match self {
                    $($ty::$($variant)+ => ($key, $label),)+
                };
                $crate::view_cmd::ViewCmdSpec::new(self.cmd(), $crate::view_cmd::CommandId::new(key), label)
            }
        }
    };
}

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
    /// An action of the view without shortcut, submenu or context menu place (made by a view's command enum or a
    /// [`SharedCmd`]).
    pub const fn new(cmd: ViewCmd, key: CommandId, label: &'static str) -> Self {
        Self {
            cmd,
            key,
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
