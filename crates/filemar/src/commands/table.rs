//! The command table: label, shortcut, menu position. Order within a menu is the menu order; `group` changes
//! produce separators. Shortcuts follow Explorer and the browsers (`filemar-ui` §6). A [`Command`] is one entry,
//! found by its id with [`Command::get`].

use super::cmd::{Cmd, Menu, NO_FOLDER_COLOR, alt, ctrl, ctrl_alt, ctrl_shift, key, shift};
use crate::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_core::settings::ViewMode;
use filemar_fs::compare::CompareMode;
use filemar_fs::compare::Keep;
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::{FolderPlacement, SortKey};
use filemar_i18n::tr_mark;
use filemar_scenes::calendar::DateKind;
use std::collections::HashMap;
use std::sync::LazyLock;

const fn c(
    id: Cmd,
    menu: Menu,
    group: u8,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
    ready: bool,
) -> Command {
    Command { id, label, default_shortcut: shortcut, menu, group, submenu: None, part: 0, ready }
}

const fn sub(id: Cmd, menu: Menu, group: u8, submenu: &'static str, label: &'static str, ready: bool) -> Command {
    Command { id, label, default_shortcut: None, menu, group, submenu: Some(submenu), part: 0, ready }
}

const fn sub_key(
    id: Cmd,
    menu: Menu,
    group: u8,
    submenu: &'static str,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
) -> Command {
    Command { id, label, default_shortcut: shortcut, menu, group, submenu: Some(submenu), part: 0, ready: true }
}

/// `command` in part `part` of its submenu (a separator divides the parts).
const fn part(mut command: Command, part: u8) -> Command {
    command.part = part;
    command
}

use Menu::*;

/// Position of every command in [`COMMANDS`].
static INDEX: LazyLock<HashMap<Cmd, u16>> =
    LazyLock::new(|| COMMANDS.iter().enumerate().map(|(i, c)| (c.id, i as u16)).collect());

/// The position of `cmd` in [`COMMANDS`].
pub(super) fn index(cmd: Cmd) -> Option<usize> {
    INDEX.get(&cmd).map(|&i| i as usize)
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
};

impl Command {
    /// The command for `id`. A parametrized id without an entry (a bug; the test
    /// `every_parametrized_command_is_in_the_table` walks them) gets a hidden placeholder instead of a panic: no
    /// label, no shortcut, never shown.
    pub(crate) fn get(id: Cmd) -> &'static Command {
        match index(id) {
            Some(i) => &COMMANDS[i],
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
            _ => matches!(
                self.id,
                Cmd::FpsPickUp
                    | Cmd::FpsDrop(_)
                    | Cmd::PlatPickUp
                    | Cmd::PlatDrop(_)
                    | Cmd::PlatThrowAway
                    | Cmd::PlatCleanup
            ),
        }
    }
}

#[rustfmt::skip]
pub(crate) static COMMANDS: &[Command] = &[
    // ---- File
    c(Cmd::NewWindow, File, 0, tr_mark!("common.new_window"), ctrl(Key::N), true),
    c(Cmd::NewTab, File, 0, tr_mark!("common.new_tab"), ctrl(Key::T), true),
    c(Cmd::ReopenClosedWindow, File, 0, tr_mark!("cmd.reopen_closed_window"), None, true),
    c(Cmd::NewFolder, File, 0, tr_mark!("common.new_folder"), ctrl_shift(Key::N), true),
    c(Cmd::NewTextDocument, File, 0, tr_mark!("cmd.new_text_document"), None, true),
    c(Cmd::CreateShortcut, File, 0, tr_mark!("cmd.create_shortcut"), None, true),
    c(Cmd::Open, File, 1, tr_mark!("common.open"), key(Key::Enter), true),
    c(Cmd::OpenInNewTab, File, 1, tr_mark!("cmd.open_new_tab"), ctrl(Key::Enter), true),
    c(Cmd::OpenInNewTabGroup, File, 1, tr_mark!("cmd.open_new_tab_group"), None, true),
    c(Cmd::OpenInNewWindow, File, 1, tr_mark!("common.open_new_window"), None, true),
    c(Cmd::OpenFileLocation, File, 1, tr_mark!("common.open_file_location"), None, true),
    c(Cmd::OpenLinkTarget, File, 1, tr_mark!("cmd.open_link_target"), None, true),
    c(Cmd::OpenWith, File, 1, tr_mark!("cmd.open_with"), None, true),
    c(Cmd::RunAsAdmin, File, 1, tr_mark!("common.run_administrator"), None, true),
    c(Cmd::RestartAsAdmin, File, 1, tr_mark!("cmd.restart_filemar_administrator"), None, true),
    c(Cmd::QuickLook, File, 1, tr_mark!("cmd.quick_look"), key(Key::Space), true),
    c(Cmd::ExtractHere, File, 2, tr_mark!("cmd.extract_here"), None, true),
    c(Cmd::ExtractTo, File, 2, tr_mark!("cmd.extract_to"), None, true),
    c(Cmd::CompressToZip, File, 2, tr_mark!("cmd.compress_zip"), None, true),
    c(Cmd::OpenInSystemFileManager, File, 3, tr_mark!("cmd.open_system_file_manager"), None, true),
    c(Cmd::OpenInTerminal, File, 3, tr_mark!("cmd.open_terminal"), None, true),
    c(Cmd::ShowMoreOptions, File, 3, tr_mark!("cmd.show_more_options"), None, true),
    c(Cmd::Properties, File, 3, tr_mark!("cmd.properties"), alt(Key::Enter), true),
    c(Cmd::CloseWindow, File, 4, tr_mark!("cmd.close_window"), alt(Key::F4), true),
    c(Cmd::Exit, File, 4, tr_mark!("common.exit"), ctrl(Key::Q), true),
    // ---- Edit (undo, clipboard, organize, delete, select, marks, operations)
    c(Cmd::Undo, Edit, 0, tr_mark!("common.undo"), ctrl(Key::Z), true),
    c(Cmd::Redo, Edit, 0, tr_mark!("cmd.redo"), ctrl(Key::Y), true),
    c(Cmd::Cut, Edit, 1, tr_mark!("cmd.cut"), ctrl(Key::X), true),
    c(Cmd::Copy, Edit, 1, tr_mark!("common.copy"), ctrl(Key::C), true),
    c(Cmd::Paste, Edit, 1, tr_mark!("common.paste"), ctrl(Key::V), true),
    c(Cmd::PasteIntoFolder, Edit, 1, tr_mark!("cmd.paste_into_folder"), None, true),
    c(Cmd::CopyPath, Edit, 1, tr_mark!("cmd.copy_path"), ctrl_shift(Key::C), true),
    c(Cmd::CopyName, Edit, 1, tr_mark!("cmd.copy_name"), None, true),
    c(Cmd::Rename, Edit, 2, tr_mark!("common.rename"), key(Key::F2), true),
    c(Cmd::RenameMultiple, Edit, 2, tr_mark!("cmd.rename_multiple"), None, true),
    c(Cmd::CopyTo, Edit, 2, tr_mark!("cmd.copy_to"), None, true),
    c(Cmd::MoveTo, Edit, 2, tr_mark!("cmd.move_to"), None, true),
    c(Cmd::CopyToOtherHalf, Edit, 2, tr_mark!("cmd.copy_other_half"), key(Key::F7), true),
    c(Cmd::MoveToOtherHalf, Edit, 2, tr_mark!("cmd.move_other_half"), key(Key::F8), true),
    c(Cmd::AddToShelf, Edit, 2, tr_mark!("cmd.add_to_shelf"), ctrl_alt(Key::S), true),
    c(Cmd::ShelfCopyHere, Edit, 2, tr_mark!("cmd.shelf_copy_here"), ctrl_alt(Key::V), true),
    c(Cmd::ShelfMoveHere, Edit, 2, tr_mark!("cmd.shelf_move_here"), ctrl_alt(Key::M), true),
    c(Cmd::ClearShelf, Edit, 2, tr_mark!("cmd.clear_shelf"), None, true),
    c(Cmd::Delete, Edit, 3, tr_mark!("common.delete"), key(Key::Delete), true),
    c(Cmd::DeletePermanently, Edit, 3, tr_mark!("common.delete_permanently"), shift(Key::Delete), true),
    c(Cmd::ReplaceWithHardLinks, Edit, 3, tr_mark!("cmd.replace_with_hard_links"), None, true),
    c(Cmd::RestoreFromTrash, Edit, 3, tr_mark!("common.restore"), None, true),
    c(Cmd::EmptyTrash, Edit, 3, tr_mark!("common.empty_trash"), None, true),
    c(Cmd::SelectAll, Edit, 4, tr_mark!("cmd.select_all"), ctrl(Key::A), true),
    c(Cmd::SelectNone, Edit, 4, tr_mark!("cmd.select_none"), None, true),
    c(Cmd::InvertSelection, Edit, 4, tr_mark!("cmd.invert_selection"), None, true),
    c(Cmd::SelectByPattern, Edit, 4, tr_mark!("cmd.select_pattern"), None, true),
    c(Cmd::SelectDifferences, Edit, 4, tr_mark!("cmd.select_differences"), None, true),
    sub(Cmd::SelectDuplicates(Keep::FirstInList), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_first_in_list"), true),
    sub(Cmd::SelectDuplicates(Keep::Oldest), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_oldest"), true),
    sub(Cmd::SelectDuplicates(Keep::Newest), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_newest"), true),
    sub(Cmd::SelectDuplicates(Keep::ShortestPath), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_shortest_path"), true),
    sub(Cmd::SelectDuplicates(Keep::OriginalName), Edit, 4, tr_mark!("cmd.select_duplicates"), tr_mark!("cmd.keep_original_name"), true),
    c(Cmd::GoToDifference(true), Edit, 4, tr_mark!("cmd.next_difference"), key(Key::F9), true),
    c(Cmd::GoToDifference(false), Edit, 4, tr_mark!("cmd.previous_difference"), shift(Key::F9), true),
    c(Cmd::CopyDifferences(true), Edit, 4, tr_mark!("cmd.copy_differences_right"), None, true),
    c(Cmd::CopyDifferences(false), Edit, 4, tr_mark!("cmd.copy_differences_left"), None, true),
    sub(Cmd::FolderColor(0), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.red"), true),
    sub(Cmd::FolderColor(1), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.orange"), true),
    sub(Cmd::FolderColor(2), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.yellow"), true),
    sub(Cmd::FolderColor(3), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.green"), true),
    sub(Cmd::FolderColor(4), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.teal"), true),
    sub(Cmd::FolderColor(5), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.blue"), true),
    sub(Cmd::FolderColor(6), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.purple"), true),
    sub(Cmd::FolderColor(7), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.pink"), true),
    sub(Cmd::FolderColor(8), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.gray"), true),
    sub(Cmd::FolderColor(NO_FOLDER_COLOR), Edit, 5, tr_mark!("common.folder_color"), tr_mark!("common.no_color"), true),
    sub_key(Cmd::ToggleTag(1), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_1"), ctrl_alt(Key::Num1)),
    sub_key(Cmd::ToggleTag(2), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_2"), ctrl_alt(Key::Num2)),
    sub_key(Cmd::ToggleTag(3), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_3"), ctrl_alt(Key::Num3)),
    sub_key(Cmd::ToggleTag(4), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_4"), ctrl_alt(Key::Num4)),
    sub_key(Cmd::ToggleTag(5), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_5"), ctrl_alt(Key::Num5)),
    sub_key(Cmd::ToggleTag(6), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_6"), ctrl_alt(Key::Num6)),
    sub_key(Cmd::ToggleTag(7), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_7"), ctrl_alt(Key::Num7)),
    sub_key(Cmd::ToggleTag(8), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_8"), ctrl_alt(Key::Num8)),
    sub_key(Cmd::ToggleTag(9), Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.tag_9"), ctrl_alt(Key::Num9)),
    sub(Cmd::NewTag, Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.new_tag"), true),
    sub(Cmd::EditTags, Edit, 5, tr_mark!("common.tags"), tr_mark!("cmd.edit_tags"), true),
    // ---- View: first exactly the command bar's View button (views, content, panes), then what only the menu has
    // (zoom, sort and group, menu bar, theme, full screen, refresh).
    c(Cmd::View(ViewMode::Details), View, 0, tr_mark!("cmd.details"), None, true),
    c(Cmd::View(ViewMode::List), View, 0, tr_mark!("cmd.list"), None, true),
    c(Cmd::View(ViewMode::Tiles), View, 0, tr_mark!("cmd.tiles"), None, true),
    c(Cmd::View(ViewMode::MediumIcons), View, 0, tr_mark!("cmd.medium_icons"), None, true),
    c(Cmd::View(ViewMode::LargeIcons), View, 0, tr_mark!("cmd.large_icons"), None, true),
    // The data views (sizes, then time) and the views to explore a folder (maps and rooms, then games).
    sub(Cmd::View(ViewMode::Icicle), View, 0, tr_mark!("cmd.data_views"), tr_mark!("cmd.icicle"), true),
    sub(Cmd::View(ViewMode::Treemap), View, 0, tr_mark!("cmd.data_views"), tr_mark!("cmd.treemap"), true),
    sub(Cmd::View(ViewMode::Sunburst), View, 0, tr_mark!("cmd.data_views"), tr_mark!("cmd.sunburst"), true),
    part(sub(Cmd::View(ViewMode::Timeline), View, 0, tr_mark!("cmd.data_views"), tr_mark!("cmd.timeline"), true), 1),
    part(sub(Cmd::View(ViewMode::Calendar), View, 0, tr_mark!("cmd.data_views"), tr_mark!("cmd.calendar"), true), 1),
    sub(Cmd::View(ViewMode::Metro), View, 0, tr_mark!("cmd.explore_views"), tr_mark!("cmd.metro"), true),
    sub(Cmd::View(ViewMode::Fsn), View, 0, tr_mark!("cmd.explore_views"), tr_mark!("cmd.fsn"), true),
    sub(Cmd::View(ViewMode::Landscape), View, 0, tr_mark!("cmd.explore_views"), tr_mark!("cmd.landscape"), true),
    sub(Cmd::View(ViewMode::Library), View, 0, tr_mark!("cmd.explore_views"), tr_mark!("cmd.library"), true),
    part(sub(Cmd::View(ViewMode::Fps), View, 0, tr_mark!("cmd.explore_views"), tr_mark!("cmd.fps"), true), 1),
    part(sub(Cmd::View(ViewMode::Platformer), View, 0, tr_mark!("cmd.explore_views"), tr_mark!("cmd.platformer"), true), 1),
    c(Cmd::HiddenItems, View, 1, tr_mark!("cmd.hidden_items"), ctrl(Key::H), true),
    c(Cmd::ShowThumbnails, View, 1, tr_mark!("cmd.show_thumbnails"), None, true),
    c(Cmd::AlternatingRows, View, 1, tr_mark!("cmd.alternating_row_colors"), None, true),
    sub_key(Cmd::Sidebar, View, 2, tr_mark!("cmd.panes"), tr_mark!("common.navigation_pane"), ctrl(Key::B)),
    sub_key(Cmd::CommandBar, View, 2, tr_mark!("cmd.panes"), tr_mark!("common.command_bar"), ctrl_shift(Key::B)),
    sub(Cmd::StatusBar, View, 2, tr_mark!("cmd.panes"), tr_mark!("cmd.status_bar"), true),
    sub_key(Cmd::PreviewPane, View, 2, tr_mark!("cmd.panes"), tr_mark!("common.preview_pane"), alt(Key::P)),
    part(sub_key(Cmd::ShowShelf, View, 2, tr_mark!("cmd.panes"), tr_mark!("cmd.show_shelf"), ctrl_shift(Key::Y)), 1),
    part(sub(Cmd::PinShelf, View, 2, tr_mark!("cmd.panes"), tr_mark!("cmd.pin_shelf"), true), 1),
    c(Cmd::SplitView, View, 2, tr_mark!("cmd.split_view"), ctrl_shift(Key::D), true),
    c(Cmd::FocusOtherHalf, View, 2, tr_mark!("cmd.focus_other_half"), None, true),
    c(Cmd::ShowJobs, View, 2, tr_mark!("cmd.show_jobs"), ctrl(Key::J), true),
    // Comparing on / off, then how (the context menu shows parts 1 and 2 as "Compare options").
    sub(Cmd::CompareLists, View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_two_lists"), true),
    part(sub(Cmd::CompareMode(CompareMode::Fast), View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_time_size"), true), 1),
    part(sub(Cmd::CompareMode(CompareMode::Content), View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_content"), true), 1),
    part(sub(Cmd::CompareMode(CompareMode::Size), View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_size"), true), 1),
    part(sub(Cmd::CompareIgnoreHour, View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_ignore_hour"), true), 2),
    part(sub(Cmd::CompareSubfolders, View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_subfolders"), true), 2),
    part(sub(Cmd::CompareNavigateTogether, View, 2, tr_mark!("cmd.compare"), tr_mark!("cmd.compare_navigate_together"), true), 2),
    c(Cmd::Zoom(true), View, 3, tr_mark!("cmd.zoom_in"), ctrl(Key::Plus), true),
    c(Cmd::Zoom(false), View, 3, tr_mark!("cmd.zoom_out"), ctrl(Key::Minus), true),
    c(Cmd::TimelineVertical, View, 3, tr_mark!("cmd.timeline_vertical"), None, true),
    c(Cmd::MetroVertical, View, 3, tr_mark!("cmd.metro_vertical"), None, true),
    sub(Cmd::CalendarDate(DateKind::Modified), View, 3, tr_mark!("cmd.calendar_date"), tr_mark!("common.date_modified"), true),
    sub(Cmd::CalendarDate(DateKind::Created), View, 3, tr_mark!("cmd.calendar_date"), tr_mark!("common.date_created"), true),
    sub(Cmd::CalendarDate(DateKind::Accessed), View, 3, tr_mark!("cmd.calendar_date"), tr_mark!("common.date_accessed"), true),
    c(Cmd::LandscapeBirdsEye, View, 3, tr_mark!("cmd.landscape_birds_eye"), ctrl_shift(Key::E), true),
    c(Cmd::FsnPrune, View, 3, tr_mark!("cmd.fsn_prune"), ctrl_shift(Key::K), true),
    c(Cmd::FsnUnprune, View, 3, tr_mark!("cmd.fsn_unprune"), ctrl_shift(Key::L), true),
    c(Cmd::FsnMap, View, 3, tr_mark!("cmd.fsn_map"), ctrl_shift(Key::U), true),
    c(Cmd::FsnMatch(true), View, 3, tr_mark!("cmd.fsn_next_match"), ctrl(Key::G), true),
    c(Cmd::FsnMatch(false), View, 3, tr_mark!("cmd.fsn_previous_match"), ctrl_shift(Key::G), true),
    c(Cmd::FpsAutomap, View, 3, tr_mark!("cmd.fps_automap"), None, true),
    c(Cmd::FpsFind, View, 3, tr_mark!("cmd.fps_find"), None, true),
    c(Cmd::FpsTeleport, View, 3, tr_mark!("cmd.fps_teleport"), None, true),
    c(Cmd::FpsInventory, View, 3, tr_mark!("cmd.fps_inventory"), None, true),
    c(Cmd::FpsPickUp, View, 3, tr_mark!("cmd.fps_pick_up"), None, true),
    c(Cmd::FpsDrop(false), View, 3, tr_mark!("cmd.fps_drop_copy"), None, true),
    c(Cmd::FpsDrop(true), View, 3, tr_mark!("cmd.fps_drop_move"), None, true),
    c(Cmd::FpsEmptyInventory, View, 3, tr_mark!("cmd.fps_empty_inventory"), None, true),
    c(Cmd::PlatMap, View, 3, tr_mark!("cmd.plat_map"), None, true),
    c(Cmd::PlatOverview, View, 3, tr_mark!("cmd.plat_overview"), None, true),
    c(Cmd::PlatFind, View, 3, tr_mark!("cmd.plat_find"), None, true),
    c(Cmd::PlatTravel, View, 3, tr_mark!("cmd.plat_travel"), None, true),
    c(Cmd::PlatBackpack, View, 3, tr_mark!("cmd.plat_backpack"), None, true),
    c(Cmd::PlatPickUp, View, 3, tr_mark!("cmd.plat_pick_up"), None, true),
    c(Cmd::PlatDrop(false), View, 3, tr_mark!("cmd.plat_drop_copy"), None, true),
    c(Cmd::PlatDrop(true), View, 3, tr_mark!("cmd.plat_drop_move"), None, true),
    c(Cmd::PlatEmptyBackpack, View, 3, tr_mark!("cmd.plat_empty_backpack"), None, true),
    c(Cmd::PlatThrowAway, View, 3, tr_mark!("cmd.plat_throw_away"), None, true),
    c(Cmd::PlatCleanup, View, 3, tr_mark!("cmd.plat_cleanup"), None, true),
    sub(Cmd::SortBy(SortKey::Name), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.name"), true),
    sub(Cmd::SortBy(SortKey::Modified), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_modified"), true),
    sub(Cmd::SortBy(SortKey::Type), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.type"), true),
    sub(Cmd::SortBy(SortKey::Size), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.size"), true),
    sub(Cmd::SortBy(SortKey::Created), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_created"), true),
    sub(Cmd::SortBy(SortKey::Accessed), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_accessed"), true),
    sub(Cmd::SortBy(SortKey::Changed), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.date_changed"), true),
    sub(Cmd::SortBy(SortKey::Tags), View, 4, tr_mark!("common.sort_by"), tr_mark!("common.tags"), true),
    sub(Cmd::SortBy(SortKey::Compare), View, 4, tr_mark!("common.sort_by"), tr_mark!("list.compare_column"), true),
    sub(Cmd::SortDescending(false), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.ascending"), true),
    sub(Cmd::SortDescending(true), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.descending"), true),
    sub(Cmd::FolderPlacement(FolderPlacement::First), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.folders_first"), true),
    sub(Cmd::FolderPlacement(FolderPlacement::Last), View, 4, tr_mark!("common.sort_by"), tr_mark!("cmd.files_first"), true),
    sub(Cmd::GroupBy(GroupBy::None), View, 4, tr_mark!("common.group_by"), tr_mark!("cmd.none"), true),
    sub(Cmd::GroupBy(GroupBy::Type), View, 4, tr_mark!("common.group_by"), tr_mark!("common.type"), true),
    sub(Cmd::GroupBy(GroupBy::Modified), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_modified"), true),
    sub(Cmd::GroupBy(GroupBy::Created), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_created"), true),
    sub(Cmd::GroupBy(GroupBy::Accessed), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_accessed"), true),
    sub(Cmd::GroupBy(GroupBy::Changed), View, 4, tr_mark!("common.group_by"), tr_mark!("common.date_changed"), true),
    sub(Cmd::GroupBy(GroupBy::Size), View, 4, tr_mark!("common.group_by"), tr_mark!("common.size"), true),
    sub(Cmd::GroupBy(GroupBy::Tags), View, 4, tr_mark!("common.group_by"), tr_mark!("common.tags"), true),
    c(Cmd::CalculateFolderSizes, View, 4, tr_mark!("cmd.calculate_folder_sizes"), None, true),
    c(Cmd::SizeColumnsToFit, View, 4, tr_mark!("cmd.size_all_columns_to_fit"), None, true),
    c(Cmd::SaveFolderView, View, 4, tr_mark!("cmd.save_folder_view"), ctrl_shift(Key::S), true),
    c(Cmd::ForgetFolderView, View, 4, tr_mark!("cmd.forget_folder_view"), None, true),
    c(Cmd::AlwaysShowMenuBar, View, 5, tr_mark!("cmd.always_show_menu_bar"), None, true),
    c(Cmd::FullScreen, View, 7, tr_mark!("cmd.full_screen"), key(Key::F11), true),
    c(Cmd::FullScreenCycle, View, 7, tr_mark!("cmd.full_screen_current_tab"), shift(Key::F11), true),
    c(Cmd::Refresh, View, 8, tr_mark!("common.refresh"), key(Key::F5), true),
    // ---- Go
    c(Cmd::Back, Go, 0, tr_mark!("common.back"), alt(Key::ArrowLeft), true),
    c(Cmd::Forward, Go, 0, tr_mark!("common.forward"), alt(Key::ArrowRight), true),
    c(Cmd::ParentFolder, Go, 0, tr_mark!("cmd.parent_folder"), alt(Key::ArrowUp), true),
    c(Cmd::EnterAddress, Go, 1, tr_mark!("cmd.enter_address"), ctrl(Key::L), true),
    c(Cmd::PasteAndGo, Go, 1, tr_mark!("cmd.paste_and_go"), ctrl_shift(Key::V), true),
    c(Cmd::RecentFolders, Go, 1, tr_mark!("common.recent_folders"), alt(Key::ArrowDown), true),
    c(Cmd::RecentFiles, Go, 1, tr_mark!("cmd.recent_files"), ctrl_shift(Key::O), true),
    c(Cmd::OpenTrash, Go, 1, tr_mark!("common.trash"), None, true),
    c(Cmd::QuickJump, Go, 1, tr_mark!("cmd.quick_jump"), ctrl(Key::P), true),
    c(Cmd::CommandPalette, Go, 1, tr_mark!("cmd.commands"), ctrl_shift(Key::P), true),
    c(Cmd::FocusNextPane, Go, 1, tr_mark!("cmd.next_pane"), key(Key::F6), true),
    c(Cmd::FocusPreviousPane, Go, 1, tr_mark!("cmd.previous_pane"), shift(Key::F6), true),
    c(Cmd::Filter, Go, 2, tr_mark!("cmd.filter"), ctrl(Key::F), true),
    c(Cmd::SearchSubfolders, Go, 2, tr_mark!("common.search_subfolders"), ctrl_shift(Key::F), true),
    c(Cmd::SearchContents, Go, 2, tr_mark!("common.search_file_contents"), ctrl_shift(Key::I), true),
    c(Cmd::NewSavedSearch, Go, 3, tr_mark!("cmd.new_saved_search"), ctrl_alt(Key::F), true),
    c(Cmd::EditSavedSearch, Go, 3, tr_mark!("cmd.edit_saved_search"), None, true),
    c(Cmd::DeleteSavedSearch, Go, 3, tr_mark!("cmd.delete_saved_search"), None, true),
    // ---- Tabs
    c(Cmd::CloseTab, Tabs, 0, tr_mark!("common.close_tab"), ctrl(Key::W), true),
    c(Cmd::ReopenClosedTab, Tabs, 0, tr_mark!("common.reopen_closed_tab"), ctrl_shift(Key::T), true),
    c(Cmd::DuplicateTab, Tabs, 0, tr_mark!("common.duplicate_tab"), None, true),
    c(Cmd::PinTab, Tabs, 0, tr_mark!("common.pin_tab"), None, true),
    c(Cmd::MoveTabToNewWindow, Tabs, 0, tr_mark!("common.move_tab_new_window"), None, true),
    c(Cmd::CloseOtherTabs, Tabs, 1, tr_mark!("common.close_other_tabs"), None, true),
    c(Cmd::CloseTabsToRight, Tabs, 1, tr_mark!("common.close_tabs_right"), None, true),
    c(Cmd::AddTabToNewGroup, Tabs, 2, tr_mark!("common.add_tab_new_group"), None, true),
    c(Cmd::RemoveTabFromGroup, Tabs, 2, tr_mark!("cmd.remove_tab_group"), None, true),
    c(Cmd::RenameTabGroup, Tabs, 2, tr_mark!("common.rename_group"), None, true),
    c(Cmd::TabSessions, Tabs, 2, tr_mark!("cmd.tab_sessions"), None, true),
    c(Cmd::ListAllTabs, Tabs, 3, tr_mark!("common.list_all_tabs"), ctrl_shift(Key::A), true),
    c(Cmd::NextTab, Tabs, 3, tr_mark!("cmd.next_tab"), ctrl(Key::Tab), true),
    c(Cmd::PreviousTab, Tabs, 3, tr_mark!("cmd.previous_tab"), ctrl_shift(Key::Tab), true),
    sub_key(Cmd::SwitchTab(1), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_1"), ctrl(Key::Num1)),
    sub_key(Cmd::SwitchTab(2), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_2"), ctrl(Key::Num2)),
    sub_key(Cmd::SwitchTab(3), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_3"), ctrl(Key::Num3)),
    sub_key(Cmd::SwitchTab(4), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_4"), ctrl(Key::Num4)),
    sub_key(Cmd::SwitchTab(5), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_5"), ctrl(Key::Num5)),
    sub_key(Cmd::SwitchTab(6), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_6"), ctrl(Key::Num6)),
    sub_key(Cmd::SwitchTab(7), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_7"), ctrl(Key::Num7)),
    sub_key(Cmd::SwitchTab(8), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.tab_8"), ctrl(Key::Num8)),
    sub_key(Cmd::SwitchTab(9), Tabs, 3, tr_mark!("cmd.go_tab"), tr_mark!("cmd.last_tab"), ctrl(Key::Num9)),
    // ---- Shell (Ctrl+` also matches the key left of 1 on layouts without a backtick key, see `app::terminal`)
    c(Cmd::ToggleShell, Shell, 0, tr_mark!("cmd.show_shell"), ctrl(Key::Backtick), true),
    c(Cmd::NewShell, Shell, 0, tr_mark!("cmd.new_shell"), None, true),
    c(Cmd::NewShellTab, Shell, 0, tr_mark!("cmd.new_shell_tab"), ctrl_shift(Key::Backtick), true),
    c(Cmd::ShellsBelow, Shell, 2, tr_mark!("cmd.shells_below_list"), None, true),
    c(Cmd::RestartShell, Shell, 3, tr_mark!("common.restart_shell"), None, true),
    c(Cmd::ClearScrollback, Shell, 3, tr_mark!("common.clear_scrollback"), None, true),
    c(Cmd::MoveShellToTab, Shell, 3, tr_mark!("common.move_shell_new_tab"), None, true),
    c(Cmd::MoveShellToFolderTab, Shell, 3, tr_mark!("common.move_shell_folder_tab"), None, true),
    c(Cmd::CloseShell, Shell, 3, tr_mark!("common.close_shell"), None, true),
    c(Cmd::ShellAsOtherUser, Shell, 4, tr_mark!("cmd.open_shell_other_user"), None, true),
    // ---- Favorites, Tools, Help
    c(Cmd::ToggleFavorite, Favorites, 0, tr_mark!("common.favorite"), ctrl(Key::D), true),
    c(Cmd::AddToFavorites, Favorites, 1, tr_mark!("common.add_favorites"), None, true),
    c(Cmd::RemoveFromFavorites, Favorites, 1, tr_mark!("common.remove_favorites"), None, true),
    c(Cmd::Settings, Tools, 0, tr_mark!("cmd.settings"), ctrl(Key::Comma), true),
    c(Cmd::DiskUsage, Tools, 0, tr_mark!("cmd.disk_usage"), None, true),
    c(Cmd::CompareFiles, Tools, 0, tr_mark!("cmd.compare_files"), ctrl_shift(Key::M), true),
    c(Cmd::EditCustomCommands, Tools, 1, tr_mark!("cmd.custom_commands"), None, true),
    c(Cmd::ConnectToServer, Tools, 2, tr_mark!("cmd.connect_server"), None, true),
    c(Cmd::DisconnectServer, Tools, 2, tr_mark!("cmd.disconnect_server"), None, true),
    c(Cmd::NewSyncPair, Tools, 3, tr_mark!("cmd.new_sync_pair"), None, true),
    c(Cmd::SyncNow, Tools, 3, tr_mark!("cmd.sync_now"), None, true),
    c(Cmd::CloudSettings, Tools, 3, tr_mark!("cmd.cloud_settings"), None, true),
    c(Cmd::KeyboardShortcuts, Help, 0, tr_mark!("common.keyboard_shortcuts"), key(Key::F1), true),
    c(Cmd::CheckForUpdates, Help, 0, tr_mark!("cmd.check_updates"), None, true),
    c(Cmd::About, Help, 0, tr_mark!("common.about_filemar"), None, true),
];

const fn k(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// Second shortcuts known from Explorer and the browsers. Not editable; they stay active while the command keeps
/// its default shortcut (see `shortcuts_by_specificity`).
#[rustfmt::skip]
pub(crate) static ALIASES: &[(Cmd, KeyboardShortcut)] = &[
    (Cmd::CloseTab, k(Modifiers::CTRL, Key::F4)),
    (Cmd::Filter, k(Modifiers::CTRL, Key::E)),
    // Before the filter: F3 goes to the FSN view's next match while it has one (as in the browsers' find bar).
    (Cmd::FsnMatch(true), k(Modifiers::NONE, Key::F3)),
    (Cmd::FsnMatch(false), k(Modifiers::SHIFT, Key::F3)),
    (Cmd::Filter, k(Modifiers::NONE, Key::F3)),
    (Cmd::QuickJump, k(Modifiers::CTRL, Key::K)),
    (Cmd::EnterAddress, k(Modifiers::ALT, Key::D)),
    (Cmd::EnterAddress, k(Modifiers::NONE, Key::F4)),
    (Cmd::Refresh, k(Modifiers::CTRL, Key::R)),
    (Cmd::NextTab, k(Modifiers::CTRL, Key::PageDown)),
    (Cmd::PreviousTab, k(Modifiers::CTRL, Key::PageUp)),
    (Cmd::Redo, k(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Z)),
];
