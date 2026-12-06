//! The command table: label, shortcut, menu position. Order within a menu is the menu order; `group` changes
//! produce separators. Shortcuts follow Explorer and the browsers (`filemar-ui` §6). A [`Command`] is one entry,
//! found by its id with [`Command::get`]. Its columns say who runs it ([`Owner`]) and what kind it is ([`Kind`]: a
//! setting's toggle is flipped and checked by the window itself, never by its owner).

use super::cmd::{Cmd, Menu, alt, ctrl, ctrl_alt, ctrl_shift, key, shift};
use super::owner::Owner;
use crate::tabs::Half;
use filemar_core::folder_colors::PaletteColor;
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_core::settings::Settings;
use filemar_core::step::Step;
use filemar_core::zoom::ZoomStep;
use filemar_fs::compare::CompareMode;
use filemar_fs::compare::Keep;
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::{FolderPlacement, SortDirection, SortKey};
use filemar_i18n::tr_mark;
use filemar_view::view_cmd::{CmdKind, ViewCmdSpec};
use std::collections::HashMap;
use std::sync::LazyLock;

/// An entry of the table until it names its owner ([`Draft::by`]): an entry without one does not compile.
struct Draft(Command);

impl Draft {
    /// The entry flips the boolean setting `toggle` names (the window runs and checks it, [`Kind::Toggle`]).
    const fn toggles(mut self, toggle: Toggle) -> Self {
        self.0.kind = Kind::Toggle(toggle);
        self
    }

    /// The entry, run and answered by the part `owner` names.
    const fn by(mut self, owner: Owner) -> Command {
        self.0.owner = owner;
        self.0
    }
}

/// What running a command does.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Its owner runs it and answers its state.
    Action,
    /// Flips a boolean setting; the window runs it and shows the setting as its check mark (the owner still answers
    /// whether it can run now).
    Toggle(Toggle),
}

/// A boolean setting a command flips: how to read it and how to flip it.
#[derive(Clone, Copy)]
pub(crate) struct Toggle {
    pub(crate) get: fn(&Settings) -> bool,
    pub(crate) flip: fn(&mut Settings),
}

/// The [`Toggle`] of the setting at `$($field).+` (`setting!(compare.subfolders)`).
macro_rules! setting {
    ($($field:ident).+) => {
        Toggle { get: |s| s.$($field).+, flip: |s| s.$($field).+ = !s.$($field).+ }
    };
}

/// A command; its owner is set by [`Draft::by`].
const fn command(
    id: Cmd,
    menu: Menu,
    group: u8,
    submenu: Option<&'static str>,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
    ready: bool,
) -> Draft {
    Draft(Command {
        id,
        label,
        default_shortcut: shortcut,
        menu,
        group,
        submenu,
        part: 0,
        ready,
        owner: Owner::List,
        kind: Kind::Action,
    })
}

const fn c(
    id: Cmd,
    menu: Menu,
    group: u8,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
    ready: bool,
) -> Draft {
    command(id, menu, group, None, label, shortcut, ready)
}

const fn sub(id: Cmd, menu: Menu, group: u8, submenu: &'static str, label: &'static str, ready: bool) -> Draft {
    command(id, menu, group, Some(submenu), label, None, ready)
}

const fn sub_key(
    id: Cmd,
    menu: Menu,
    group: u8,
    submenu: &'static str,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
) -> Draft {
    command(id, menu, group, Some(submenu), label, shortcut, true)
}

/// `command` in part `part` of its submenu (a separator divides the parts).
const fn part(mut draft: Draft, part: u8) -> Draft {
    draft.0.part = part;
    draft
}

use Menu::*;
use PaletteColor::{Blue, Gray, Green, Orange, Pink, Purple, Red, Teal, Yellow};

/// Position of every command in [`COMMANDS`].
static INDEX: LazyLock<HashMap<Cmd, CommandIx>> =
    LazyLock::new(|| CommandIx::all().map(|i| (i.command().id, i)).collect());

/// A position in [`COMMANDS`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CommandIx(u16);

impl CommandIx {
    /// The position of `cmd`.
    pub(super) fn of(cmd: Cmd) -> Option<CommandIx> {
        INDEX.get(&cmd).copied()
    }

    /// Every position, in table order.
    pub(super) fn all() -> impl Iterator<Item = CommandIx> {
        (0..COMMANDS.len()).map(|i| CommandIx(i as u16))
    }

    pub(super) fn command(self) -> &'static Command {
        &COMMANDS[self.0 as usize]
    }

    /// The position as an index of a list in table order.
    pub(super) fn get(self) -> usize {
        self.0 as usize
    }
}

/// Commands this platform (or this process) cannot run, set once at start.
static UNAVAILABLE: std::sync::OnceLock<Vec<Cmd>> = std::sync::OnceLock::new();

/// The platform's name of the trash ("Recycle Bin" on Windows), set once at start.
static TRASH_NAME: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// Hides the commands the platform cannot run (call once at start).
pub(crate) fn set_platform() {
    let platform = filemar_platform::current();
    let _ = TRASH_NAME.set(platform.capabilities().trash_name);
    let mut unavailable = Vec::new();
    if platform.launcher().elevation().is_none() {
        unavailable.extend([Cmd::RestartAsAdmin, Cmd::ShellAsOtherUser, Cmd::RunAsAdmin]);
    } else if platform.launcher().is_elevated() {
        unavailable.push(Cmd::RestartAsAdmin);
    }
    if filemar_platform::ui_thread().native_menu().is_none() {
        unavailable.push(Cmd::ShowMoreOptions);
    }
    let _ = UNAVAILABLE.set(unavailable);
}

#[derive(Clone, Copy)]
pub(crate) struct Command {
    pub(crate) id: Cmd,
    /// Label as a message id (translated by [`Command::text`]).
    pub(crate) label: &'static str,
    /// Shortcut unless the user changed it (`commands::keymap`).
    pub(crate) default_shortcut: Option<KeyboardShortcut>,
    pub(crate) menu: Menu,
    /// Commands of one group stand together; a separator divides groups.
    pub(crate) group: u8,
    /// Shown in this submenu of [`Self::menu`] instead of directly in it.
    pub(crate) submenu: Option<&'static str>,
    /// Commands of one part of a submenu stand together; a separator divides its parts.
    pub(crate) part: u8,
    /// Implemented. Commands of later phases are registered (ids, shortcuts reserved) but hidden until then.
    pub(crate) ready: bool,
    /// The part of the window that runs it and answers its state.
    pub(crate) owner: Owner,
    /// An action of its owner or a setting's toggle.
    pub(crate) kind: Kind,
}

/// [`Command::get`]'s answer for an id that is not in the table.
static MISSING: Command = Command {
    id: Cmd::CommandPalette,
    label: "",
    default_shortcut: None,
    menu: Menu::Help,
    group: 0,
    submenu: None,
    part: 0,
    ready: false,
    owner: Owner::List,
    kind: Kind::Action,
};

impl Command {
    /// The command for `id`. A parametrized id without an entry (a bug; the test
    /// `every_parametrized_command_is_in_the_table` walks them) gets a hidden placeholder instead of a panic: no
    /// label, no shortcut, never shown.
    pub(crate) fn get(id: Cmd) -> &'static Command {
        match CommandIx::of(id) {
            Some(i) => i.command(),
            None => {
                debug_assert!(false, "{id:?} is not in the command table");
                &MISSING
            }
        }
    }

    /// The label in the UI language (the trash commands use the platform's name of the trash).
    pub(crate) fn text(&self) -> &'static str {
        let recycle_bin = TRASH_NAME.get() == Some(&"common.recycle_bin");
        filemar_i18n::t(match self.id {
            Cmd::OpenTrash if recycle_bin => tr_mark!("common.recycle_bin"),
            Cmd::EmptyTrash if recycle_bin => tr_mark!("cmd.empty_recycle_bin"),
            _ => self.label,
        })
    }

    /// The submenu's name in the UI language.
    pub(crate) fn submenu_text(&self) -> Option<&'static str> {
        self.submenu.map(filemar_i18n::t)
    }

    /// Shown in menus, the palette and the shortcut list: implemented, and possible on this platform.
    pub(crate) fn shown(&self) -> bool {
        self.ready && !UNAVAILABLE.get().is_some_and(|u| u.contains(&self.id))
    }

    /// Works on the list's items or selection (open, clipboard, rename, move, delete, select, colors and tags, the
    /// views' pick-up and drop), so its key never reaches the list while another pane has the keyboard.
    pub(crate) fn acts_on_items(&self) -> bool {
        match (self.menu, self.group) {
            (Menu::File, 1..=3) => self.id != Cmd::RestartAsAdmin,
            (Menu::Edit, 1..=5) => self.id != Cmd::ClearShelf,
            _ => match self.id {
                Cmd::ForView(vc) => crate::app::views::registry().command(vc).is_some_and(|c| c.on_items),
                _ => false,
            },
        }
    }
}

/// The commands in menu order: the table before the views' modes, the modes of the registered views
/// (`filemar_view::registry`), the table after them.
pub(crate) static COMMANDS: LazyLock<Vec<Command>> = LazyLock::new(|| {
    let modes = crate::app::views::registry()
        .modes()
        .map(|m| part(command(Cmd::View(m.mode), View, 0, m.submenu, m.label, None, true), m.part).by(Owner::List));
    let commands = crate::app::views::registry().commands().map(view_command);
    let after_commands = AFTER_VIEW_COMMANDS.iter().copied();
    BEFORE_VIEWS
        .iter()
        .copied()
        .chain(modes)
        .chain(AFTER_VIEWS.iter().copied())
        .chain(commands)
        .chain(after_commands)
        .collect()
});

/// A view's own command as an entry of the View menu: run by the list (the shown view), a setting's toggle flipped by
/// the window.
fn view_command(spec: &ViewCmdSpec) -> Command {
    let mut draft = command(Cmd::ForView(spec.cmd), View, 3, spec.submenu, spec.label, spec.shortcut, true);
    if let CmdKind::Toggle(t) = spec.kind {
        draft = draft.toggles(Toggle { get: t.get, flip: t.flip });
    }
    draft.by(Owner::List)
}

/// The table before the views' modes.
#[rustfmt::skip]
static BEFORE_VIEWS: &[Command] = &[
    // ---- File
    c(Cmd::NewWindow, File, 0, tr_mark!("common.new_window"), ctrl(Key::N), true).by(Owner::Link),
    c(Cmd::NewTab, File, 0, tr_mark!("common.new_tab"), ctrl(Key::T), true).by(Owner::Workspace),
    c(Cmd::ReopenClosedWindow, File, 0, tr_mark!("cmd.reopen_closed_window"), None, true).by(Owner::Link),
    c(Cmd::NewFolder, File, 0, tr_mark!("common.new_folder"), ctrl_shift(Key::N), true).by(Owner::List),
    c(Cmd::NewTextDocument, File, 0, tr_mark!("cmd.new_text_document"), None, true).by(Owner::List),
    c(Cmd::CreateShortcut, File, 0, tr_mark!("cmd.create_shortcut"), None, true).by(Owner::Items),
    c(Cmd::Open, File, 1, tr_mark!("common.open"), key(Key::Enter), true).by(Owner::List),
    c(Cmd::OpenInNewTab, File, 1, tr_mark!("cmd.open_new_tab"), ctrl(Key::Enter), true).by(Owner::List),
    c(Cmd::OpenInNewTabGroup, File, 1, tr_mark!("cmd.open_new_tab_group"), None, true).by(Owner::Workspace),
    c(Cmd::OpenInNewWindow, File, 1, tr_mark!("common.open_new_window"), None, true).by(Owner::Link),
    c(Cmd::OpenFileLocation, File, 1, tr_mark!("common.open_file_location"), None, true).by(Owner::List),
    c(Cmd::OpenLinkTarget, File, 1, tr_mark!("cmd.open_link_target"), None, true).by(Owner::List),
    c(Cmd::OpenWith, File, 1, tr_mark!("cmd.open_with"), None, true).by(Owner::Items),
    c(Cmd::RunAsAdmin, File, 1, tr_mark!("common.run_administrator"), None, true).by(Owner::Items),
    c(Cmd::RestartAsAdmin, File, 1, tr_mark!("cmd.restart_filemar_administrator"), None, true).by(Owner::Workspace),
    c(Cmd::QuickLook, File, 1, tr_mark!("cmd.quick_look"), key(Key::Space), true).by(Owner::Preview),
    c(Cmd::ExtractHere, File, 2, tr_mark!("cmd.extract_here"), None, true).by(Owner::Transfers),
    c(Cmd::ExtractTo, File, 2, tr_mark!("cmd.extract_to"), None, true).by(Owner::Transfers),
    c(Cmd::CompressToZip, File, 2, tr_mark!("cmd.compress_zip"), None, true).by(Owner::Transfers),
    c(Cmd::OpenInSystemFileManager, File, 3, tr_mark!("cmd.open_system_file_manager"), None, true).by(Owner::Items),
    c(Cmd::OpenInTerminal, File, 3, tr_mark!("cmd.open_terminal"), None, true).by(Owner::Items),
    c(Cmd::ShowMoreOptions, File, 3, tr_mark!("cmd.show_more_options"), None, true).by(Owner::Items),
    c(Cmd::Properties, File, 3, tr_mark!("cmd.properties"), alt(Key::Enter), true).by(Owner::List),
    c(Cmd::CloseWindow, File, 4, tr_mark!("cmd.close_window"), alt(Key::F4), true).by(Owner::Link),
    c(Cmd::Exit, File, 4, tr_mark!("common.exit"), ctrl(Key::Q), true).by(Owner::Link),
    // ---- Edit (undo, clipboard, organize, delete, select, marks, operations)
    c(Cmd::Undo, Edit, 0, tr_mark!("common.undo"), ctrl(Key::Z), true).by(Owner::Transfers),
    c(Cmd::Redo, Edit, 0, tr_mark!("cmd.redo"), ctrl(Key::Y), true).by(Owner::Transfers),
    c(Cmd::Cut, Edit, 1, tr_mark!("cmd.cut"), ctrl(Key::X), true).by(Owner::Transfers),
    c(Cmd::Copy, Edit, 1, tr_mark!("common.copy"), ctrl(Key::C), true).by(Owner::Transfers),
    c(Cmd::Paste, Edit, 1, tr_mark!("common.paste"), ctrl(Key::V), true).by(Owner::Transfers),
    c(Cmd::PasteIntoFolder, Edit, 1, tr_mark!("cmd.paste_into_folder"), None, true).by(Owner::Transfers),
    c(Cmd::CopyPath, Edit, 1, tr_mark!("cmd.copy_path"), ctrl_shift(Key::C), true).by(Owner::List),
    c(Cmd::CopyName, Edit, 1, tr_mark!("cmd.copy_name"), None, true).by(Owner::List),
    c(Cmd::Rename, Edit, 2, tr_mark!("common.rename"), key(Key::F2), true).by(Owner::List),
    c(Cmd::RenameMultiple, Edit, 2, tr_mark!("cmd.rename_multiple"), None, true).by(Owner::List),
    c(Cmd::CopyTo, Edit, 2, tr_mark!("cmd.copy_to"), None, true).by(Owner::Transfers),
    c(Cmd::MoveTo, Edit, 2, tr_mark!("cmd.move_to"), None, true).by(Owner::Transfers),
    c(Cmd::CopyToOtherHalf, Edit, 2, tr_mark!("cmd.copy_other_half"), key(Key::F7), true).by(Owner::Transfers),
    c(Cmd::MoveToOtherHalf, Edit, 2, tr_mark!("cmd.move_other_half"), key(Key::F8), true).by(Owner::Transfers),
    c(Cmd::AddToShelf, Edit, 2, tr_mark!("cmd.add_to_shelf"), ctrl_alt(Key::S), true).by(Owner::Shelf),
    c(Cmd::ShelfCopyHere, Edit, 2, tr_mark!("cmd.shelf_copy_here"), ctrl_alt(Key::V), true).by(Owner::Shelf),
    c(Cmd::ShelfMoveHere, Edit, 2, tr_mark!("cmd.shelf_move_here"), ctrl_alt(Key::M), true).by(Owner::Shelf),
    c(Cmd::ClearShelf, Edit, 2, tr_mark!("cmd.clear_shelf"), None, true).by(Owner::Shelf),
    c(Cmd::Delete, Edit, 3, tr_mark!("common.delete"), key(Key::Delete), true).by(Owner::Transfers),
    c(Cmd::DeletePermanently, Edit, 3, tr_mark!("common.delete_permanently"), shift(Key::Delete), true).by(Owner::Transfers),
    c(Cmd::ReplaceWithHardLinks, Edit, 3, tr_mark!("cmd.replace_with_hard_links"), None, true).by(Owner::Compare),
    c(Cmd::RestoreFromTrash, Edit, 3, tr_mark!("common.restore"), None, true).by(Owner::Transfers),
    c(Cmd::EmptyTrash, Edit, 3, tr_mark!("common.empty_trash"), None, true).by(Owner::Transfers),
    c(Cmd::SelectAll, Edit, 4, tr_mark!("cmd.select_all"), ctrl(Key::A), true).by(Owner::List),
    c(Cmd::SelectNone, Edit, 4, tr_mark!("cmd.select_none"), None, true).by(Owner::List),
    c(Cmd::InvertSelection, Edit, 4, tr_mark!("cmd.invert_selection"), None, true).by(Owner::List),
    c(Cmd::SelectByPattern, Edit, 4, tr_mark!("cmd.select_pattern"), None, true).by(Owner::List),
    c(Cmd::SelectDifferences, Edit, 4, tr_mark!("cmd.select_differences"), None, true).by(Owner::List),
    sub(Cmd::SelectDuplicates(Keep::FirstInList), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_first_in_list"), true).by(Owner::List),
    sub(Cmd::SelectDuplicates(Keep::Oldest), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_oldest"), true).by(Owner::List),
    sub(Cmd::SelectDuplicates(Keep::Newest), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_newest"), true).by(Owner::List),
    sub(Cmd::SelectDuplicates(Keep::ShortestPath), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_shortest_path"), true).by(Owner::List),
    sub(Cmd::SelectDuplicates(Keep::OriginalName), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_original_name"), true).by(Owner::List),
    c(Cmd::GoToDifference(Step::Next), Edit, 4, tr_mark!("cmd.next_difference"), key(Key::F9), true).by(Owner::List),
    c(Cmd::GoToDifference(Step::Previous), Edit, 4, tr_mark!("cmd.previous_difference"), shift(Key::F9), true).by(Owner::List),
    c(Cmd::CopyDifferences(Half::Right), Edit, 4, tr_mark!("cmd.copy_differences_right"), None, true).by(Owner::Compare),
    c(Cmd::CopyDifferences(Half::Left), Edit, 4, tr_mark!("cmd.copy_differences_left"), None, true).by(Owner::Compare),
    sub(Cmd::FolderColor(Some(Red)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.red"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(Some(Orange)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.orange"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(Some(Yellow)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.yellow"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(Some(Green)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.green"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(Some(Teal)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.teal"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(Some(Blue)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.blue"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(Some(Purple)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.purple"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(Some(Pink)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.pink"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(Some(Gray)), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.gray"), true).by(Owner::Transfers),
    sub(Cmd::FolderColor(None), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.no_color"), true).by(Owner::Transfers),
    sub_key(Cmd::ToggleTag(1), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_1"), ctrl_alt(Key::Num1)).by(Owner::Items),
    sub_key(Cmd::ToggleTag(2), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_2"), ctrl_alt(Key::Num2)).by(Owner::Items),
    sub_key(Cmd::ToggleTag(3), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_3"), ctrl_alt(Key::Num3)).by(Owner::Items),
    sub_key(Cmd::ToggleTag(4), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_4"), ctrl_alt(Key::Num4)).by(Owner::Items),
    sub_key(Cmd::ToggleTag(5), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_5"), ctrl_alt(Key::Num5)).by(Owner::Items),
    sub_key(Cmd::ToggleTag(6), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_6"), ctrl_alt(Key::Num6)).by(Owner::Items),
    sub_key(Cmd::ToggleTag(7), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_7"), ctrl_alt(Key::Num7)).by(Owner::Items),
    sub_key(Cmd::ToggleTag(8), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_8"), ctrl_alt(Key::Num8)).by(Owner::Items),
    sub_key(Cmd::ToggleTag(9), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_9"), ctrl_alt(Key::Num9)).by(Owner::Items),
    sub(Cmd::NewTag, Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.new_tag"), true).by(Owner::Items),
    sub(Cmd::EditTags, Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.edit_tags"), true).by(Owner::Dialogs),
];

/// The table after the views' modes (which come from the registry, [`COMMANDS`]).
#[rustfmt::skip]
static AFTER_VIEWS: &[Command] = &[
    // ---- View: first exactly the command bar's View button (the views' modes, content, panes), then what only the
    // menu has (zoom, sort and group, menu bar, theme, full screen, refresh).
    c(Cmd::HiddenItems, View, 1, tr_mark!("cmd.hidden_items"), ctrl(Key::H), true).toggles(setting!(list.show_hidden)).by(Owner::List),
    c(Cmd::ShowThumbnails, View, 1, tr_mark!("cmd.show_thumbnails"), None, true).toggles(setting!(list.show_thumbnails)).by(Owner::List),
    c(Cmd::AlternatingRows, View, 1, tr_mark!("cmd.alternating_row_colors"), None, true).toggles(setting!(list.alternating_rows)).by(Owner::List),
    sub_key(Cmd::Sidebar, View, 2, tr_mark!("cmd.panes"), tr_mark!("common.navigation_pane"), ctrl(Key::B)).toggles(setting!(layout.show_sidebar)).by(Owner::Pane),
    sub_key(Cmd::CommandBar, View, 2, tr_mark!("cmd.panes"), tr_mark!("common.command_bar"), ctrl_shift(Key::B)).toggles(setting!(layout.show_command_bar)).by(Owner::Frame),
    sub(Cmd::StatusBar, View, 2, tr_mark!("cmd.panes"), tr_mark!("cmd.status_bar"), true).toggles(setting!(layout.show_status_bar)).by(Owner::StatusBar),
    sub_key(Cmd::PreviewPane, View, 2, tr_mark!("cmd.panes"), tr_mark!("common.preview_pane"), alt(Key::P)).toggles(setting!(layout.show_preview)).by(Owner::Preview),
    part(sub_key(Cmd::ShowShelf, View, 2, tr_mark!("cmd.panes"), tr_mark!("cmd.show_shelf"), ctrl_shift(Key::Y)), 1).by(Owner::Shelf),
    part(sub(Cmd::PinShelf, View, 2, tr_mark!("cmd.panes"), tr_mark!("cmd.pin_shelf"), true), 1).by(Owner::Shelf),
    c(Cmd::SplitView, View, 2, tr_mark!("cmd.split_view"), ctrl_shift(Key::D), true).by(Owner::Workspace),
    c(Cmd::FocusOtherHalf, View, 2, tr_mark!("cmd.focus_other_half"), None, true).by(Owner::Workspace),
    c(Cmd::ShowJobs, View, 2, tr_mark!("cmd.show_jobs"), ctrl(Key::J), true).by(Owner::Workspace),
    // Comparing on / off, then how (the context menu shows parts 1 and 2 as "Compare options").
    sub(Cmd::CompareLists, View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_two_lists"), true).by(Owner::Compare),
    part(sub(Cmd::CompareMode(CompareMode::Fast), View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_time_size"), true), 1).by(Owner::List),
    part(sub(Cmd::CompareMode(CompareMode::Content), View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_content"), true), 1).by(Owner::List),
    part(sub(Cmd::CompareMode(CompareMode::Size), View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_size"), true), 1).by(Owner::List),
    part(sub(Cmd::CompareIgnoreHour, View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_ignore_hour"), true), 2).toggles(setting!(search.compare.ignore_hour)).by(Owner::List),
    part(sub(Cmd::CompareSubfolders, View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_subfolders"), true), 2).toggles(setting!(search.compare.subfolders)).by(Owner::List),
    part(sub(Cmd::CompareNavigateTogether, View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_navigate_together"), true), 2).toggles(setting!(search.compare_navigate_together)).by(Owner::List),
    c(Cmd::Zoom(ZoomStep::In), View, 3, tr_mark!("cmd.zoom_in"), ctrl(Key::Plus), true).by(Owner::List),
    c(Cmd::Zoom(ZoomStep::Out), View, 3, tr_mark!("cmd.zoom_out"), ctrl(Key::Minus), true).by(Owner::List),
];

/// The table after the views' own commands (which come from the registry, [`COMMANDS`]).
#[rustfmt::skip]
static AFTER_VIEW_COMMANDS: &[Command] = &[
    sub(Cmd::SortBy(SortKey::Name), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.name"), true).by(Owner::List),
    sub(Cmd::SortBy(SortKey::Modified), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_modified"), true).by(Owner::List),
    sub(Cmd::SortBy(SortKey::Type), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.type"), true).by(Owner::List),
    sub(Cmd::SortBy(SortKey::Size), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.size"), true).by(Owner::List),
    sub(Cmd::SortBy(SortKey::Created), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_created"), true).by(Owner::List),
    sub(Cmd::SortBy(SortKey::Accessed), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_accessed"), true).by(Owner::List),
    sub(Cmd::SortBy(SortKey::Changed), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_changed"), true).by(Owner::List),
    sub(Cmd::SortBy(SortKey::Tags), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.tags"), true).by(Owner::List),
    sub(Cmd::SortBy(SortKey::Compare), View, 4, tr_mark!("common.sort_by"), tr_mark!("list.compare_column"), true).by(Owner::List),
    sub(Cmd::SortDirection(SortDirection::Ascending), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.ascending"), true).by(Owner::List),
    sub(Cmd::SortDirection(SortDirection::Descending), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.descending"), true).by(Owner::List),
    sub(Cmd::FolderPlacement(FolderPlacement::First), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.folders_first"), true).by(Owner::List),
    sub(Cmd::FolderPlacement(FolderPlacement::Last), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.files_first"), true).by(Owner::List),
    sub(Cmd::GroupBy(GroupBy::None), View, 4, tr_mark!("common.group_by"), tr_mark!("cmd.none"), true).by(Owner::List),
    sub(Cmd::GroupBy(GroupBy::Type), View, 4, tr_mark!("common.group_by"), tr_mark!("common.type"), true).by(Owner::List),
    sub(Cmd::GroupBy(GroupBy::Modified), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_modified"), true).by(Owner::List),
    sub(Cmd::GroupBy(GroupBy::Created), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_created"), true).by(Owner::List),
    sub(Cmd::GroupBy(GroupBy::Accessed), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_accessed"), true).by(Owner::List),
    sub(Cmd::GroupBy(GroupBy::Changed), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_changed"), true).by(Owner::List),
    sub(Cmd::GroupBy(GroupBy::Size), View, 4, tr_mark!("common.group_by"), tr_mark!("common.size"), true).by(Owner::List),
    sub(Cmd::GroupBy(GroupBy::Tags), View, 4, tr_mark!("common.group_by"), tr_mark!("common.tags"), true).by(Owner::List),
    c(Cmd::CalculateFolderSizes, View, 4, tr_mark!("cmd.calculate_folder_sizes"), None, true).by(Owner::List),
    c(Cmd::SizeColumnsToFit, View, 4, tr_mark!("cmd.size_all_columns_to_fit"), None, true).by(Owner::List),
    c(Cmd::SaveFolderView, View, 4, tr_mark!("cmd.save_folder_view"), ctrl_shift(Key::S), true).by(Owner::List),
    c(Cmd::ForgetFolderView, View, 4, tr_mark!("cmd.forget_folder_view"), None, true).by(Owner::List),
    c(Cmd::AlwaysShowMenuBar, View, 5, tr_mark!("cmd.always_show_menu_bar"), None, true).toggles(setting!(appearance.always_show_menu)).by(Owner::Menus),
    c(Cmd::FullScreen, View, 7, tr_mark!("cmd.full_screen"), key(Key::F11), true).by(Owner::Frame),
    c(Cmd::FullScreenCycle, View, 7, tr_mark!("cmd.full_screen_current_tab"), shift(Key::F11), true).by(Owner::Frame),
    c(Cmd::Refresh, View, 8, tr_mark!("common.refresh"), key(Key::F5), true).by(Owner::List),
    // ---- Go
    c(Cmd::Back, Go, 0, tr_mark!("common.back"), alt(Key::ArrowLeft), true).by(Owner::Navigator),
    c(Cmd::Forward, Go, 0, tr_mark!("common.forward"), alt(Key::ArrowRight), true).by(Owner::Navigator),
    c(Cmd::ParentFolder, Go, 0, tr_mark!("cmd.parent_folder"), alt(Key::ArrowUp), true).by(Owner::Navigator),
    c(Cmd::EnterAddress, Go, 1, tr_mark!("cmd.enter_address"), ctrl(Key::L), true).by(Owner::Navigator),
    c(Cmd::PasteAndGo, Go, 1, tr_mark!("cmd.paste_and_go"), ctrl_shift(Key::V), true).by(Owner::Navigator),
    c(Cmd::RecentFolders, Go, 1, tr_mark!("common.recent_folders"), alt(Key::ArrowDown), true).by(Owner::Navigator),
    c(Cmd::RecentFiles, Go, 1, tr_mark!("cmd.recent_files"), ctrl_shift(Key::O), true).by(Owner::Palette),
    c(Cmd::OpenTrash, Go, 1, tr_mark!("common.trash"), None, true).by(Owner::Transfers),
    c(Cmd::QuickJump, Go, 1, tr_mark!("cmd.quick_jump"), ctrl(Key::P), true).by(Owner::Palette),
    c(Cmd::CommandPalette, Go, 1, tr_mark!("cmd.commands"), ctrl_shift(Key::P), true).by(Owner::Palette),
    c(Cmd::FocusNextPane, Go, 1, tr_mark!("cmd.next_pane"), key(Key::F6), true).by(Owner::Frame),
    c(Cmd::FocusPreviousPane, Go, 1, tr_mark!("cmd.previous_pane"), shift(Key::F6), true).by(Owner::Frame),
    c(Cmd::Filter, Go, 2, tr_mark!("cmd.filter"), ctrl(Key::F), true).by(Owner::Search),
    c(Cmd::SearchSubfolders, Go, 2, tr_mark!("common.search_subfolders"), ctrl_shift(Key::F), true).by(Owner::Search),
    c(Cmd::SearchContents, Go, 2, tr_mark!("common.search_file_contents"), ctrl_shift(Key::I), true).by(Owner::Search),
    c(Cmd::NewSavedSearch, Go, 3, tr_mark!("cmd.new_saved_search"), ctrl_alt(Key::F), true).by(Owner::Items),
    c(Cmd::EditSavedSearch, Go, 3, tr_mark!("cmd.edit_saved_search"), None, true).by(Owner::Items),
    c(Cmd::DeleteSavedSearch, Go, 3, tr_mark!("cmd.delete_saved_search"), None, true).by(Owner::Items),
    // ---- Tabs
    c(Cmd::CloseTab, Tabs, 0, tr_mark!("common.close_tab"), ctrl(Key::W), true).by(Owner::Workspace),
    c(Cmd::ReopenClosedTab, Tabs, 0, tr_mark!("common.reopen_closed_tab"), ctrl_shift(Key::T), true).by(Owner::Workspace),
    c(Cmd::DuplicateTab, Tabs, 0, tr_mark!("common.duplicate_tab"), None, true).by(Owner::Workspace),
    c(Cmd::PinTab, Tabs, 0, tr_mark!("common.pin_tab"), None, true).by(Owner::Workspace),
    c(Cmd::MoveTabToNewWindow, Tabs, 0, tr_mark!("common.move_tab_new_window"), None, true).by(Owner::Workspace),
    c(Cmd::CloseOtherTabs, Tabs, 1, tr_mark!("common.close_other_tabs"), None, true).by(Owner::Workspace),
    c(Cmd::CloseTabsToRight, Tabs, 1, tr_mark!("common.close_tabs_right"), None, true).by(Owner::Workspace),
    c(Cmd::AddTabToNewGroup, Tabs, 2, tr_mark!("common.add_tab_new_group"), None, true).by(Owner::Workspace),
    c(Cmd::RemoveTabFromGroup, Tabs, 2, tr_mark!("cmd.remove_tab_group"), None, true).by(Owner::Workspace),
    c(Cmd::RenameTabGroup, Tabs, 2, tr_mark!("common.rename_group"), None, true).by(Owner::Workspace),
    c(Cmd::TabSessions, Tabs, 2, tr_mark!("cmd.tab_sessions"), None, true).by(Owner::Workspace),
    c(Cmd::ListAllTabs, Tabs, 3, tr_mark!("common.list_all_tabs"), ctrl_shift(Key::A), true).by(Owner::Workspace),
    c(Cmd::NextTab, Tabs, 3, tr_mark!("cmd.next_tab"), ctrl(Key::Tab), true).by(Owner::Workspace),
    c(Cmd::PreviousTab, Tabs, 3, tr_mark!("cmd.previous_tab"), ctrl_shift(Key::Tab), true).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(1), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_1"), ctrl(Key::Num1)).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(2), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_2"), ctrl(Key::Num2)).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(3), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_3"), ctrl(Key::Num3)).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(4), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_4"), ctrl(Key::Num4)).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(5), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_5"), ctrl(Key::Num5)).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(6), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_6"), ctrl(Key::Num6)).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(7), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_7"), ctrl(Key::Num7)).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(8), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_8"), ctrl(Key::Num8)).by(Owner::Workspace),
    sub_key(Cmd::SwitchTab(9), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.last_tab"), ctrl(Key::Num9)).by(Owner::Workspace),
    // ---- Shell (Ctrl+` also matches the key left of 1 on layouts without a backtick key, see `app::terminal`)
    c(Cmd::ToggleShell, Shell, 0, tr_mark!("cmd.show_shell"), ctrl(Key::Backtick), true).by(Owner::Workspace),
    c(Cmd::NewShell, Shell, 0, tr_mark!("cmd.new_shell"), None, true).by(Owner::Workspace),
    c(Cmd::NewShellTab, Shell, 0, tr_mark!("cmd.new_shell_tab"), ctrl_shift(Key::Backtick), true).by(Owner::Workspace),
    c(Cmd::ShellsBelow, Shell, 2, tr_mark!("cmd.shells_below_list"), None, true).by(Owner::Workspace),
    c(Cmd::RestartShell, Shell, 3, tr_mark!("common.restart_shell"), None, true).by(Owner::Workspace),
    c(Cmd::ClearScrollback, Shell, 3, tr_mark!("common.clear_scrollback"), None, true).by(Owner::Workspace),
    c(Cmd::MoveShellToTab, Shell, 3, tr_mark!("common.move_shell_new_tab"), None, true).by(Owner::Workspace),
    c(Cmd::MoveShellToFolderTab, Shell, 3, tr_mark!("common.move_shell_folder_tab"), None, true).by(Owner::Workspace),
    c(Cmd::CloseShell, Shell, 3, tr_mark!("common.close_shell"), None, true).by(Owner::Workspace),
    c(Cmd::ShellAsOtherUser, Shell, 4, tr_mark!("cmd.open_shell_other_user"), None, true).by(Owner::Workspace),
    // ---- Favorites, Tools, Help
    c(Cmd::ToggleFavorite, Favorites, 0, tr_mark!("common.favorite"), ctrl(Key::D), true).by(Owner::List),
    c(Cmd::AddToFavorites, Favorites, 1, tr_mark!("common.add_favorites"), None, true).by(Owner::List),
    c(Cmd::RemoveFromFavorites, Favorites, 1, tr_mark!("common.remove_favorites"), None, true).by(Owner::List),
    c(Cmd::Settings, Tools, 0, tr_mark!("cmd.settings"), ctrl(Key::Comma), true).by(Owner::Dialogs),
    c(Cmd::DiskUsage, Tools, 0, tr_mark!("cmd.disk_usage"), None, true).by(Owner::List),
    c(Cmd::CompareFiles, Tools, 0, tr_mark!("cmd.compare_files"), ctrl_shift(Key::M), true).by(Owner::Compare),
    c(Cmd::EditCustomCommands, Tools, 1, tr_mark!("cmd.custom_commands"), None, true).by(Owner::Dialogs),
    c(Cmd::ConnectToServer, Tools, 2, tr_mark!("cmd.connect_server"), None, true).by(Owner::Items),
    c(Cmd::DisconnectServer, Tools, 2, tr_mark!("cmd.disconnect_server"), None, true).by(Owner::Items),
    c(Cmd::NewSyncPair, Tools, 3, tr_mark!("cmd.new_sync_pair"), None, true).by(Owner::Items),
    c(Cmd::SyncNow, Tools, 3, tr_mark!("cmd.sync_now"), None, true).by(Owner::Items),
    c(Cmd::CloudSettings, Tools, 3, tr_mark!("cmd.cloud_settings"), None, true).by(Owner::Dialogs),
    c(Cmd::KeyboardShortcuts, Help, 0, tr_mark!("common.keyboard_shortcuts"), key(Key::F1), true).by(Owner::Dialogs),
    c(Cmd::CheckForUpdates, Help, 0, tr_mark!("cmd.check_updates"), None, true).by(Owner::Dialogs),
    c(Cmd::About, Help, 0, tr_mark!("common.about_filemar"), None, true).by(Owner::Dialogs),
];

const fn k(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// Second shortcuts known from Explorer and the browsers. Not editable; they stay active while the command keeps
/// its default shortcut (see `shortcuts_by_specificity`).
pub(crate) static ALIASES: LazyLock<Vec<(Cmd, KeyboardShortcut)>> = LazyLock::new(|| {
    // The views' first: F3 goes to the FSN view's next match while it has one, else to the filter (as in the
    // browsers' find bar).
    let views = crate::app::views::registry()
        .commands()
        .flat_map(|c| c.aliases.iter().map(move |&alias| (Cmd::ForView(c.cmd), alias)));
    views.chain(WINDOW_ALIASES.iter().copied()).collect()
});

/// The window's own second shortcuts.
#[rustfmt::skip]
static WINDOW_ALIASES: &[(Cmd, KeyboardShortcut)] = &[
    (Cmd::CloseTab, k(Modifiers::CTRL, Key::F4)),
    (Cmd::Filter, k(Modifiers::CTRL, Key::E)),
    (Cmd::Filter, k(Modifiers::NONE, Key::F3)),
    (Cmd::QuickJump, k(Modifiers::CTRL, Key::K)),
    (Cmd::EnterAddress, k(Modifiers::ALT, Key::D)),
    (Cmd::EnterAddress, k(Modifiers::NONE, Key::F4)),
    (Cmd::Refresh, k(Modifiers::CTRL, Key::R)),
    (Cmd::NextTab, k(Modifiers::CTRL, Key::PageDown)),
    (Cmd::PreviousTab, k(Modifiers::CTRL, Key::PageUp)),
    (Cmd::Redo, k(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Z)),
];
