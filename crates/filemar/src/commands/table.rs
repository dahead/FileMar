//! The command table: every [`Command`] in menu order. Order within a menu is the menu order; `group` changes produce
//! separators. Shortcuts follow Explorer and the browsers, on a Mac the Finder ([`Draft::mac`] where Cmd in the place of
//! Ctrl is not enough). Each entry names its owner and its
//! scope; the commands with an argument have one entry per value, made from the argument's values.

use super::cmd::{Cmd, Menu, alt, ctrl, ctrl_alt, ctrl_shift, key, shift};
use super::command::{Command, Draft, Toggle, command};
use super::owner::Owner;
use super::scope::Scope::{Folder, Items, Window};
use super::slots::{TabSlot, TagSlot};
use super::submenu::Submenu;
use crate::tabs::Half;
use crate::toolbar::Glyph;
use filemar_core::folder_colors::PaletteColor;
use filemar_core::keys::{Key, Keyboard, KeyboardShortcut, Modifiers};
use filemar_core::settings::ColumnId;
use filemar_core::step::Step;
use filemar_core::toolbar::ToolbarGroup;
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_fs::compare::CompareMode;
use filemar_fs::compare::Keep;
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::{FolderPlacement, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::keys::keyboard;
use filemar_view::view_cmd::{CmdKind, ViewCmdSpec};
use filemar_view::view_submenu::SubmenuPart::{Second, Third};
use std::sync::LazyLock;

/// The [`Toggle`] of the setting at `$($field).+` (`setting!(compare.subfolders)`).
macro_rules! setting {
    ($($field:ident).+) => {
        Toggle { get: |s| s.$($field).+, flip: |s| s.$($field).+ = !s.$($field).+ }
    };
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

const fn sub(id: Cmd, menu: Menu, group: u8, submenu: Submenu, label: &'static str, ready: bool) -> Draft {
    command(id, menu, group, Some(submenu), label, None, ready)
}

const fn sub_key(
    id: Cmd,
    menu: Menu,
    group: u8,
    submenu: Submenu,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
) -> Draft {
    command(id, menu, group, Some(submenu), label, shortcut, true)
}

use Menu::*;

/// The commands in menu order: the table's runs with the entries made per argument value (folder colors, tags,
/// tabs, groups of the command bar) between them, the modes and commands of the registered views (`filemar_view::registry`) and a sort command
/// per registered column.
pub(crate) static COMMANDS: LazyLock<Vec<Command>> = LazyLock::new(|| {
    let registry = crate::app::views::registry();
    let modes = registry.modes().map(|m| {
        let submenu = m.submenu.map(Submenu::View);
        command(Cmd::View(m.mode), View, 0, submenu, m.label, None, true).part(m.part).by(Owner::List).on(Folder)
    });
    let palette = PaletteColor::ALL.map(|c| folder_color(Some(c)));
    let colors = palette.into_iter().chain([pick_folder_color(), folder_color(None)]);
    let tags = TagSlot::ALL.map(toggle_tag);
    let tabs = TabSlot::ALL.map(switch_tab);
    let mut all = Vec::with_capacity(256);
    all.extend_from_slice(FILE_EDIT);
    all.extend(colors);
    all.extend(tags);
    all.extend_from_slice(TAG_TOOLS);
    all.extend(modes);
    all.extend_from_slice(AFTER_VIEWS);
    all.extend(ToolbarGroup::ALL.map(toolbar_group));
    all.extend_from_slice(AFTER_TOOLBAR_GROUPS);
    all.extend(registry.commands().map(view_command));
    all.extend(crate::app::columns::registry().specs().iter().map(|spec| sort_by(spec.id, spec.label)));
    all.extend_from_slice(VIEW_TO_TABS);
    all.extend(tabs);
    all.extend_from_slice(SHELL_TO_HELP);
    let keyboard = keyboard();
    all.into_iter().map(|command| command.on_keyboard(keyboard)).collect()
});

/// A view's own command as an entry of the View menu: run by the list (the shown view), a setting's toggle flipped by
/// the window.
fn view_command(spec: &ViewCmdSpec) -> Command {
    let submenu = spec.submenu.map(Submenu::View);
    let mut draft = command(Cmd::ForView(spec.cmd), View, 3, submenu, spec.label, spec.shortcut, true);
    if let CmdKind::Toggle(t) = spec.kind {
        draft = draft.toggles(Toggle { get: t.get, flip: t.flip });
    }
    draft.by(Owner::List).on(if spec.on_items { Items } else { Folder })
}

/// View → Sort by → the column `column`, one entry per registered column (the menus offer those the list shows).
fn sort_by(column: ColumnId, label: &'static str) -> Command {
    sub(Cmd::SortBy(column), View, 4, Submenu::SortBy, label, true).by(Owner::List).on(Folder)
}

/// Edit → Folder color → `color` (`None`: no color).
fn folder_color(color: Option<PaletteColor>) -> Command {
    let label = color.map_or(tr_mark!("common.no_color"), PaletteColor::message_id);
    sub(Cmd::FolderColor(color), Edit, 5, Submenu::FolderColor, label, true).by(Owner::Transfers).on(Items)
}

/// Edit → Folder color → "Custom color…": any color from the color dialog.
fn pick_folder_color() -> Command {
    let label = tr_mark!("color.custom_color");
    sub(Cmd::PickFolderColor, Edit, 5, Submenu::FolderColor, label, true).by(Owner::Transfers).on(Items)
}

/// Edit → Tags → the tag at `slot` (Ctrl+Alt+1 … 9).
fn toggle_tag(slot: TagSlot) -> Command {
    let shortcut = ctrl_alt(slot.key());
    sub_key(Cmd::ToggleTag(slot), Edit, 5, Submenu::Tags, slot.label(), shortcut).by(Owner::Items).on(Items)
}

/// View → Command bar → `group`, shown or hidden.
fn toolbar_group(group: ToolbarGroup) -> Command {
    sub(Cmd::ToolbarGroup(group), View, 2, Submenu::CommandBar, group.title(), true).by(Owner::Menus).on(Window)
}

/// Tabs → Go to tab → the tab at `slot` (Ctrl+1 … 9).
fn switch_tab(slot: TabSlot) -> Command {
    let shortcut = ctrl(slot.key());
    sub_key(Cmd::SwitchTab(slot), Tabs, 3, Submenu::GoToTab, slot.label(), shortcut).by(Owner::Workspace).on(Window)
}

/// The table before the folder colors.
#[rustfmt::skip]
static FILE_EDIT: &[Command] = &[
    // ---- File
    sub_key(Cmd::NewWindow, File, 0, Submenu::New, tr_mark!("common.new_window"), ctrl(Key::N)).by(Owner::Link).on(Window),
    sub_key(Cmd::NewTab, File, 0, Submenu::New, tr_mark!("common.new_tab"), ctrl(Key::T)).by(Owner::Workspace).on(Window),
    sub_key(Cmd::NewFolder, File, 0, Submenu::New, tr_mark!("common.new_folder"), ctrl_shift(Key::N)).part(Second).by(Owner::List).on(Folder),
    sub(Cmd::NewTextDocument, File, 0, Submenu::New, tr_mark!("cmd.new_text_document"), true).part(Second).by(Owner::List).on(Folder),
    sub(Cmd::CreateShortcut, File, 0, Submenu::New, tr_mark!("cmd.create_shortcut"), true).part(Second).by(Owner::Items).on(Folder),
    c(Cmd::ReopenClosedWindow, File, 0, tr_mark!("cmd.reopen_closed_window"), None, true).by(Owner::Link).on(Window),
    c(Cmd::Open, File, 1, tr_mark!("common.open"), key(Key::Enter), true).by(Owner::List).on(Items),
    sub_key(Cmd::OpenInNewTab, File, 1, Submenu::OpenIn, tr_mark!("cmd.open_new_tab"), ctrl(Key::Enter)).by(Owner::List).on(Items),
    sub(Cmd::OpenInNewTabGroup, File, 1, Submenu::OpenIn, tr_mark!("cmd.open_new_tab_group"), true).by(Owner::Workspace).on(Items),
    sub(Cmd::OpenInNewWindow, File, 1, Submenu::OpenIn, tr_mark!("common.open_new_window"), true).by(Owner::Link).on(Items),
    sub(Cmd::OpenInSystemFileManager, File, 1, Submenu::OpenIn, tr_mark!("cmd.open_system_file_manager"), true).part(Second).by(Owner::Items).on(Items),
    sub(Cmd::OpenInTerminal, File, 1, Submenu::OpenIn, tr_mark!("cmd.open_terminal"), true).part(Second).by(Owner::Items).on(Items),
    sub(Cmd::OpenWith, File, 1, Submenu::OpenWith, tr_mark!("cmd.open_with"), true).by(Owner::Items).on(Items),
    sub(Cmd::RunAsAdmin, File, 1, Submenu::OpenWith, tr_mark!("common.run_administrator"), true).by(Owner::Items).on(Items),
    c(Cmd::OpenFileLocation, File, 1, tr_mark!("common.open_file_location"), None, true).by(Owner::List).on(Items),
    c(Cmd::OpenLinkTarget, File, 1, tr_mark!("cmd.open_link_target"), None, true).by(Owner::List).on(Items),
    c(Cmd::QuickLook, File, 1, tr_mark!("cmd.quick_look"), key(Key::Space), true).by(Owner::Preview).on(Items),
    c(Cmd::ExtractHere, File, 2, tr_mark!("cmd.extract_here"), None, true).by(Owner::Transfers).on(Items),
    c(Cmd::ExtractTo, File, 2, tr_mark!("cmd.extract_to"), None, true).by(Owner::Transfers).on(Items),
    c(Cmd::CompressToZip, File, 2, tr_mark!("cmd.compress_zip"), None, true).by(Owner::Transfers).on(Items),
    c(Cmd::ShowMoreOptions, File, 3, tr_mark!("cmd.show_more_options"), None, true).by(Owner::Items).on(Items),
    c(Cmd::Properties, File, 3, tr_mark!("cmd.properties"), alt(Key::Enter), true).mac(k(Modifiers::CMD, Key::I)).by(Owner::List).on(Items),
    c(Cmd::RestartAsAdmin, File, 4, tr_mark!("cmd.restart_filemar_administrator"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::CloseWindow, File, 4, tr_mark!("cmd.close_window"), alt(Key::F4), true).mac(k(CMD_SHIFT, Key::W)).by(Owner::Link).on(Window),
    c(Cmd::Exit, File, 4, tr_mark!("common.exit"), ctrl(Key::Q), true).by(Owner::Link).on(Window),
    // ---- Edit (undo, clipboard, organize, delete, select, marks, operations)
    c(Cmd::Undo, Edit, 0, tr_mark!("common.undo"), ctrl(Key::Z), true).by(Owner::Transfers).on(Window),
    c(Cmd::Redo, Edit, 0, tr_mark!("cmd.redo"), ctrl(Key::Y), true).mac(k(CMD_SHIFT, Key::Z)).by(Owner::Transfers).on(Window),
    c(Cmd::Cut, Edit, 1, tr_mark!("cmd.cut"), ctrl(Key::X), true).glyph(Glyph::Cut).by(Owner::Transfers).on(Items),
    c(Cmd::Copy, Edit, 1, tr_mark!("common.copy"), ctrl(Key::C), true).glyph(Glyph::Copy).by(Owner::Transfers).on(Items),
    c(Cmd::Paste, Edit, 1, tr_mark!("common.paste"), ctrl(Key::V), true).glyph(Glyph::Paste).by(Owner::Transfers).on(Items),
    c(Cmd::PasteIntoFolder, Edit, 1, tr_mark!("cmd.paste_into_folder"), None, true).by(Owner::Transfers).on(Items),
    c(Cmd::CopyPath, Edit, 1, tr_mark!("cmd.copy_path"), ctrl_shift(Key::C), true).by(Owner::List).on(Items),
    c(Cmd::CopyName, Edit, 1, tr_mark!("cmd.copy_name"), None, true).by(Owner::List).on(Items),
    c(Cmd::Rename, Edit, 2, tr_mark!("common.rename"), key(Key::F2), true).glyph(Glyph::Rename).by(Owner::List).on(Items),
    c(Cmd::RenameMultiple, Edit, 2, tr_mark!("cmd.rename_multiple"), None, true).by(Owner::List).on(Items),
    c(Cmd::CopyTo, Edit, 2, tr_mark!("cmd.copy_to"), None, true).by(Owner::Transfers).on(Items),
    c(Cmd::MoveTo, Edit, 2, tr_mark!("cmd.move_to"), None, true).by(Owner::Transfers).on(Items),
    c(Cmd::CopyToOtherHalf, Edit, 2, tr_mark!("cmd.copy_other_half"), key(Key::F7), true).by(Owner::Transfers).on(Items),
    c(Cmd::MoveToOtherHalf, Edit, 2, tr_mark!("cmd.move_other_half"), key(Key::F8), true).by(Owner::Transfers).on(Items),
    c(Cmd::AddToShelf, Edit, 2, tr_mark!("cmd.add_to_shelf"), ctrl_alt(Key::S), true).by(Owner::Shelf).on(Items),
    c(Cmd::ShelfCopyHere, Edit, 2, tr_mark!("cmd.shelf_copy_here"), ctrl_alt(Key::V), true).by(Owner::Shelf).on(Items),
    c(Cmd::ShelfMoveHere, Edit, 2, tr_mark!("cmd.shelf_move_here"), ctrl_alt(Key::M), true).by(Owner::Shelf).on(Items),
    c(Cmd::ClearShelf, Edit, 2, tr_mark!("cmd.clear_shelf"), None, true).by(Owner::Shelf).on(Window),
    c(Cmd::Delete, Edit, 3, tr_mark!("common.delete"), key(Key::Delete), true).glyph(Glyph::Delete).mac(k(Modifiers::CMD, Key::Backspace)).by(Owner::Transfers).on(Items),
    c(Cmd::DeletePermanently, Edit, 3, tr_mark!("common.delete_permanently"), shift(Key::Delete), true).mac(k(CMD_ALT, Key::Backspace)).by(Owner::Transfers).on(Items),
    c(Cmd::ReplaceWithHardLinks, Edit, 3, tr_mark!("cmd.replace_with_hard_links"), None, true).by(Owner::Compare).on(Items),
    c(Cmd::RestoreFromTrash, Edit, 3, tr_mark!("common.restore"), None, true).by(Owner::Transfers).on(Items),
    c(Cmd::EmptyTrash, Edit, 3, tr_mark!("common.empty_trash"), None, true).by(Owner::Transfers).on(Items),
    c(Cmd::SelectAll, Edit, 4, tr_mark!("cmd.select_all"), ctrl(Key::A), true).by(Owner::List).on(Items),
    c(Cmd::SelectNone, Edit, 4, tr_mark!("cmd.select_none"), None, true).by(Owner::List).on(Items),
    c(Cmd::InvertSelection, Edit, 4, tr_mark!("cmd.invert_selection"), None, true).by(Owner::List).on(Items),
    c(Cmd::SelectByPattern, Edit, 4, tr_mark!("cmd.select_pattern"), None, true).by(Owner::List).on(Items),
    c(Cmd::SelectDifferences, Edit, 4, tr_mark!("cmd.select_differences"), None, true).by(Owner::List).on(Items),
    sub(Cmd::SelectDuplicates(Keep::FirstInList), Edit, 4, Submenu::SelectDuplicates, tr_mark!("cmd.keep_first_in_list"), true).by(Owner::List).on(Items),
    sub(Cmd::SelectDuplicates(Keep::Oldest), Edit, 4, Submenu::SelectDuplicates, tr_mark!("cmd.keep_oldest"), true).by(Owner::List).on(Items),
    sub(Cmd::SelectDuplicates(Keep::Newest), Edit, 4, Submenu::SelectDuplicates, tr_mark!("cmd.keep_newest"), true).by(Owner::List).on(Items),
    sub(Cmd::SelectDuplicates(Keep::ShortestPath), Edit, 4, Submenu::SelectDuplicates, tr_mark!("cmd.keep_shortest_path"), true).by(Owner::List).on(Items),
    sub(Cmd::SelectDuplicates(Keep::OriginalName), Edit, 4, Submenu::SelectDuplicates, tr_mark!("cmd.keep_original_name"), true).by(Owner::List).on(Items),
    c(Cmd::GoToDifference(Step::Next), Edit, 4, tr_mark!("cmd.next_difference"), key(Key::F9), true).by(Owner::List).on(Items),
    c(Cmd::GoToDifference(Step::Previous), Edit, 4, tr_mark!("cmd.previous_difference"), shift(Key::F9), true).by(Owner::List).on(Items),
    c(Cmd::CopyDifferences(Half::Right), Edit, 4, tr_mark!("cmd.copy_differences_right"), None, true).by(Owner::Compare).on(Items),
    c(Cmd::CopyDifferences(Half::Left), Edit, 4, tr_mark!("cmd.copy_differences_left"), None, true).by(Owner::Compare).on(Items),
];

/// The Tags submenu after the tags.
#[rustfmt::skip]
static TAG_TOOLS: &[Command] = &[
    sub(Cmd::NewTag, Edit, 5, Submenu::Tags, tr_mark!("cmd.new_tag"), true).by(Owner::Items).on(Items),
    sub(Cmd::EditTags, Edit, 5, Submenu::Tags, tr_mark!("cmd.edit_tags"), true).by(Owner::Dialogs).on(Window),
];

/// The table after the views' modes, up to the command bar's groups.
#[rustfmt::skip]
static AFTER_VIEWS: &[Command] = &[
    // ---- View: first exactly the command bar's View button (the views' modes, content, panes), then what only the
    // menu has (zoom, sort and group, menu bar, theme, full screen, refresh).
    c(Cmd::HiddenItems, View, 1, tr_mark!("cmd.hidden_items"), ctrl(Key::H), true).toggles(setting!(list.show_hidden)).glyph(Glyph::Eye).mac(k(CMD_SHIFT, Key::H)).by(Owner::List).on(Window),
    c(Cmd::DuplicateEntries, View, 1, tr_mark!("cmd.duplicate_entries"), None, true).toggles(setting!(list.show_duplicate_entries)).by(Owner::List).on(Window),
    c(Cmd::ShowThumbnails, View, 1, tr_mark!("cmd.show_thumbnails"), None, true).toggles(setting!(list.show_thumbnails)).by(Owner::List).on(Window),
    c(Cmd::ThumbnailsAhead, View, 1, tr_mark!("cmd.thumbnails_ahead"), None, true).toggles(setting!(list.thumbnails_ahead)).glyph(Glyph::ThumbnailsAhead).by(Owner::List).on(Window),
    c(Cmd::AlternatingRows, View, 1, tr_mark!("cmd.alternating_row_colors"), None, true).toggles(setting!(list.alternating_rows)).by(Owner::List).on(Window),
    sub_key(Cmd::Sidebar, View, 2, Submenu::Panes, tr_mark!("common.navigation_pane"), ctrl(Key::B)).toggles(setting!(layout.show_sidebar)).glyph(Glyph::NavPane).by(Owner::Pane).on(Window),
    sub_key(Cmd::CommandBar, View, 2, Submenu::Panes, tr_mark!("common.command_bar"), ctrl_shift(Key::B)).toggles(setting!(layout.show_command_bar)).glyph(Glyph::CommandBar).by(Owner::Frame).on(Window),
    sub(Cmd::StatusBar, View, 2, Submenu::Panes, tr_mark!("cmd.status_bar"), true).toggles(setting!(layout.show_status_bar)).by(Owner::StatusBar).on(Window),
    sub_key(Cmd::PreviewPane, View, 2, Submenu::Panes, tr_mark!("common.preview_pane"), alt(Key::P)).toggles(setting!(layout.show_preview)).glyph(Glyph::PreviewPane).mac(k(CMD_ALT, Key::P)).by(Owner::Preview).on(Window),
    sub_key(Cmd::ShowShelf, View, 2, Submenu::Panes, tr_mark!("cmd.show_shelf"), ctrl_shift(Key::Y)).part(Second).by(Owner::Shelf).on(Window),
    sub(Cmd::PinShelf, View, 2, Submenu::Panes, tr_mark!("cmd.pin_shelf"), true).part(Second).by(Owner::Shelf).on(Window),
];

/// The table after the command bar's groups, up to the views' own commands.
#[rustfmt::skip]
static AFTER_TOOLBAR_GROUPS: &[Command] = &[
    c(Cmd::SplitView, View, 2, tr_mark!("cmd.split_view"), ctrl_shift(Key::D), true).by(Owner::Workspace).on(Window),
    c(Cmd::FocusOtherHalf, View, 2, tr_mark!("cmd.focus_other_half"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::ShowJobs, View, 2, tr_mark!("cmd.show_jobs"), ctrl(Key::J), true).by(Owner::Workspace).on(Window),
    // Comparing on / off, then how and its options (the context menu offers those as "Compare by").
    sub(Cmd::CompareLists, View, 2, Submenu::Compare, tr_mark!("cmd.compare_two_lists"), true).by(Owner::Compare).on(Window),
    sub(Cmd::CompareMode(CompareMode::Fast), View, 2, Submenu::Compare, tr_mark!("cmd.compare_time_size"), true).part(Second).by(Owner::List).on(Window),
    sub(Cmd::CompareMode(CompareMode::Content), View, 2, Submenu::Compare, tr_mark!("cmd.compare_content"), true).part(Second).by(Owner::List).on(Window),
    sub(Cmd::CompareMode(CompareMode::Size), View, 2, Submenu::Compare, tr_mark!("cmd.compare_size"), true).part(Second).by(Owner::List).on(Window),
    sub(Cmd::CompareIgnoreHour, View, 2, Submenu::Compare, tr_mark!("cmd.compare_ignore_hour"), true).part(Third).toggles(setting!(search.compare.ignore_hour)).by(Owner::List).on(Window),
    sub(Cmd::CompareSubfolders, View, 2, Submenu::Compare, tr_mark!("cmd.compare_subfolders"), true).part(Third).toggles(setting!(search.compare.subfolders)).by(Owner::List).on(Window),
    sub(Cmd::CompareNavigateTogether, View, 2, Submenu::Compare, tr_mark!("cmd.compare_navigate_together"), true).part(Third).toggles(setting!(search.compare_navigate_together)).by(Owner::List).on(Window),
    c(Cmd::Zoom(ZoomChange::Step(ZoomStep::In)), View, 3, tr_mark!("cmd.zoom_in"), ctrl(Key::Plus), true).glyph(Glyph::ZoomIn).by(Owner::List).on(Folder),
    c(Cmd::Zoom(ZoomChange::Step(ZoomStep::Out)), View, 3, tr_mark!("cmd.zoom_out"), ctrl(Key::Minus), true).glyph(Glyph::ZoomOut).by(Owner::List).on(Folder),
    c(Cmd::Zoom(ZoomChange::Reset), View, 3, tr_mark!("cmd.zoom_reset"), ctrl(Key::Num0), true).glyph(Glyph::ZoomReset).by(Owner::List).on(Folder),
];

/// The table after the views' own commands, up to the tabs' places.
#[rustfmt::skip]
static VIEW_TO_TABS: &[Command] = &[
    sub(Cmd::SortDirection(SortDirection::Ascending), View, 4, Submenu::SortBy, SortDirection::Ascending.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::SortDirection(SortDirection::Descending), View, 4, Submenu::SortBy, SortDirection::Descending.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::FolderPlacement(FolderPlacement::First), View, 4, Submenu::SortBy, FolderPlacement::First.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::FolderPlacement(FolderPlacement::Last), View, 4, Submenu::SortBy, FolderPlacement::Last.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::GroupBy(GroupBy::None), View, 4, Submenu::GroupBy, GroupBy::None.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::GroupBy(GroupBy::Type), View, 4, Submenu::GroupBy, GroupBy::Type.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::GroupBy(GroupBy::Modified), View, 4, Submenu::GroupBy, GroupBy::Modified.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::GroupBy(GroupBy::Created), View, 4, Submenu::GroupBy, GroupBy::Created.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::GroupBy(GroupBy::Accessed), View, 4, Submenu::GroupBy, GroupBy::Accessed.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::GroupBy(GroupBy::Changed), View, 4, Submenu::GroupBy, GroupBy::Changed.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::GroupBy(GroupBy::Size), View, 4, Submenu::GroupBy, GroupBy::Size.label(), true).by(Owner::List).on(Folder),
    sub(Cmd::GroupBy(GroupBy::Tags), View, 4, Submenu::GroupBy, GroupBy::Tags.label(), true).by(Owner::List).on(Folder),
    c(Cmd::CalculateFolderSizes, View, 4, tr_mark!("cmd.calculate_folder_sizes"), None, true).by(Owner::List).on(Folder),
    c(Cmd::SizeColumnsToFit, View, 4, tr_mark!("cmd.size_all_columns_to_fit"), None, true).by(Owner::List).on(Folder),
    c(Cmd::SaveFolderView, View, 4, tr_mark!("cmd.save_folder_view"), ctrl_shift(Key::S), true).glyph(Glyph::Save).by(Owner::List).on(Folder),
    c(Cmd::ForgetFolderView, View, 4, tr_mark!("cmd.forget_folder_view"), None, true).glyph(Glyph::Save).by(Owner::List).on(Folder),
    c(Cmd::AlwaysShowMenuBar, View, 5, tr_mark!("cmd.always_show_menu_bar"), None, true).toggles(setting!(appearance.always_show_menu)).by(Owner::Menus).on(Window),
    c(Cmd::FloatingMode, View, 5, tr_mark!("cmd.floating_mode"), key(Key::F12), true).toggles(setting!(floating.on)).by(Owner::Frame).on(Window),
    c(Cmd::FullScreen, View, 7, tr_mark!("cmd.full_screen"), key(Key::F11), true).mac(k(CTRL_CMD, Key::F)).by(Owner::Frame).on(Window),
    c(Cmd::FullScreenCycle, View, 7, tr_mark!("cmd.full_screen_current_tab"), shift(Key::F11), true).mac(k(CTRL_CMD.plus(Modifiers::SHIFT), Key::F)).by(Owner::Frame).on(Window),
    c(Cmd::Refresh, View, 8, tr_mark!("common.refresh"), key(Key::F5), true).mac(k(Modifiers::CMD, Key::R)).by(Owner::List).on(Folder),
    // ---- Go
    c(Cmd::Back, Go, 0, tr_mark!("common.back"), alt(Key::ArrowLeft), true).by(Owner::Navigator).on(Window),
    c(Cmd::Forward, Go, 0, tr_mark!("common.forward"), alt(Key::ArrowRight), true).by(Owner::Navigator).on(Window),
    c(Cmd::ParentFolder, Go, 0, tr_mark!("cmd.parent_folder"), alt(Key::ArrowUp), true).by(Owner::Navigator).on(Folder),
    c(Cmd::EnterAddress, Go, 1, tr_mark!("cmd.enter_address"), ctrl(Key::L), true).by(Owner::Navigator).on(Window),
    c(Cmd::PasteAndGo, Go, 1, tr_mark!("cmd.paste_and_go"), ctrl_shift(Key::V), true).by(Owner::Navigator).on(Window),
    c(Cmd::RecentFolders, Go, 1, tr_mark!("common.recent_folders"), alt(Key::ArrowDown), true).by(Owner::Navigator).on(Window),
    c(Cmd::RecentFiles, Go, 1, tr_mark!("cmd.recent_files"), ctrl_shift(Key::O), true).by(Owner::Palette).on(Window),
    c(Cmd::OpenTrash, Go, 1, tr_mark!("common.trash"), None, true).by(Owner::Transfers).on(Folder),
    c(Cmd::QuickJump, Go, 1, tr_mark!("cmd.quick_jump"), ctrl(Key::P), true).by(Owner::Palette).on(Window),
    c(Cmd::CommandPalette, Go, 1, tr_mark!("cmd.commands"), ctrl_shift(Key::P), true).by(Owner::Palette).on(Window),
    c(Cmd::FocusNextPane, Go, 1, tr_mark!("cmd.next_pane"), key(Key::F6), true).by(Owner::Frame).on(Window),
    c(Cmd::FocusPreviousPane, Go, 1, tr_mark!("cmd.previous_pane"), shift(Key::F6), true).by(Owner::Frame).on(Window),
    c(Cmd::Filter, Go, 2, tr_mark!("cmd.filter"), ctrl(Key::F), true).by(Owner::Search).on(Folder),
    c(Cmd::SearchSubfolders, Go, 2, tr_mark!("common.search_subfolders"), ctrl_shift(Key::F), true).by(Owner::Search).on(Folder),
    c(Cmd::SearchContents, Go, 2, tr_mark!("common.search_file_contents"), ctrl_shift(Key::I), true).by(Owner::Search).on(Folder),
    c(Cmd::NewSavedSearch, Go, 3, tr_mark!("cmd.new_saved_search"), ctrl_alt(Key::F), true).by(Owner::Items).on(Window),
    c(Cmd::EditSavedSearch, Go, 3, tr_mark!("cmd.edit_saved_search"), None, true).by(Owner::Items).on(Window),
    c(Cmd::DeleteSavedSearch, Go, 3, tr_mark!("cmd.delete_saved_search"), None, true).by(Owner::Items).on(Window),
    // ---- Tabs
    c(Cmd::CloseTab, Tabs, 0, tr_mark!("common.close_tab"), ctrl(Key::W), true).by(Owner::Workspace).on(Window),
    c(Cmd::ReopenClosedTab, Tabs, 0, tr_mark!("common.reopen_closed_tab"), ctrl_shift(Key::T), true).by(Owner::Workspace).on(Window),
    c(Cmd::DuplicateTab, Tabs, 0, tr_mark!("common.duplicate_tab"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::PinTab, Tabs, 0, tr_mark!("common.pin_tab"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::MoveTabToNewWindow, Tabs, 0, tr_mark!("common.move_tab_new_window"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::CloseOtherTabs, Tabs, 1, tr_mark!("common.close_other_tabs"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::CloseTabsToRight, Tabs, 1, tr_mark!("common.close_tabs_right"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::AddTabToNewGroup, Tabs, 2, tr_mark!("common.add_tab_new_group"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::RemoveTabFromGroup, Tabs, 2, tr_mark!("cmd.remove_tab_group"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::RenameTabGroup, Tabs, 2, tr_mark!("common.rename_group"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::TabSessions, Tabs, 2, tr_mark!("cmd.tab_sessions"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::ListAllTabs, Tabs, 3, tr_mark!("common.list_all_tabs"), ctrl_shift(Key::A), true).by(Owner::Workspace).on(Window),
    c(Cmd::NextTab, Tabs, 3, tr_mark!("cmd.next_tab"), ctrl(Key::Tab), true).by(Owner::Workspace).on(Window),
    c(Cmd::PreviousTab, Tabs, 3, tr_mark!("cmd.previous_tab"), ctrl_shift(Key::Tab), true).by(Owner::Workspace).on(Window),
];

/// The table after the tabs' places.
#[rustfmt::skip]
static SHELL_TO_HELP: &[Command] = &[
    // ---- Shell (Ctrl+` also matches the key left of 1 on layouts without a backtick key, see `app::terminal`)
    c(Cmd::ToggleShell, Shell, 0, tr_mark!("cmd.show_shell"), ctrl(Key::Backtick), true).glyph(Glyph::Terminal).by(Owner::Workspace).on(Window),
    c(Cmd::NewShell, Shell, 0, tr_mark!("cmd.new_shell"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::NewShellTab, Shell, 0, tr_mark!("cmd.new_shell_tab"), ctrl_shift(Key::Backtick), true).by(Owner::Workspace).on(Window),
    c(Cmd::ShellsBelow, Shell, 2, tr_mark!("cmd.shells_below_list"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::RestartShell, Shell, 3, tr_mark!("common.restart_shell"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::ClearScrollback, Shell, 3, tr_mark!("common.clear_scrollback"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::MoveShellToTab, Shell, 3, tr_mark!("common.move_shell_new_tab"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::MoveShellToFolderTab, Shell, 3, tr_mark!("common.move_shell_folder_tab"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::CloseShell, Shell, 3, tr_mark!("common.close_shell"), None, true).by(Owner::Workspace).on(Window),
    c(Cmd::ShellAsOtherUser, Shell, 4, tr_mark!("cmd.open_shell_other_user"), None, true).by(Owner::Workspace).on(Window),
    // ---- Favorites, Tools, Help
    c(Cmd::ToggleFavorite, Favorites, 0, tr_mark!("common.favorite"), ctrl(Key::D), true).glyph(Glyph::Star).by(Owner::List).on(Folder),
    c(Cmd::AddToFavorites, Favorites, 1, tr_mark!("common.add_favorites"), None, true).by(Owner::List).on(Items),
    c(Cmd::RemoveFromFavorites, Favorites, 1, tr_mark!("common.remove_favorites"), None, true).by(Owner::List).on(Items),
    c(Cmd::Settings, Tools, 0, tr_mark!("cmd.settings"), ctrl(Key::Comma), true).glyph(Glyph::Gear).by(Owner::Dialogs).on(Window),
    c(Cmd::DiskUsage, Tools, 0, tr_mark!("cmd.disk_usage"), None, true).by(Owner::List).on(Folder),
    c(Cmd::CompareFiles, Tools, 0, tr_mark!("cmd.compare_files"), ctrl_shift(Key::M), true).by(Owner::Compare).on(Folder),
    c(Cmd::ScanFolder, Tools, 0, tr_mark!("cmd.scan_folder"), None, true).by(Owner::Items).on(Folder),
    c(Cmd::EditCustomCommands, Tools, 1, tr_mark!("cmd.custom_commands"), None, true).by(Owner::Dialogs).on(Window),
    c(Cmd::ConnectToServer, Tools, 2, tr_mark!("cmd.connect_server"), None, true).by(Owner::Items).on(Window),
    c(Cmd::DisconnectServer, Tools, 2, tr_mark!("cmd.disconnect_server"), None, true).by(Owner::Items).on(Window),
    c(Cmd::NewSyncPair, Tools, 3, tr_mark!("cmd.new_sync_pair"), None, true).by(Owner::Items).on(Window),
    c(Cmd::SyncNow, Tools, 3, tr_mark!("cmd.sync_now"), None, true).by(Owner::Items).on(Window),
    c(Cmd::CloudSettings, Tools, 3, tr_mark!("cmd.cloud_settings"), None, true).by(Owner::Dialogs).on(Window),
    c(Cmd::KeyboardShortcuts, Help, 0, tr_mark!("common.keyboard_shortcuts"), key(Key::F1), true).by(Owner::Dialogs).on(Window),
    c(Cmd::CheckForUpdates, Help, 0, tr_mark!("cmd.check_updates"), None, true).by(Owner::Dialogs).on(Window),
    c(Cmd::About, Help, 0, tr_mark!("common.about_filemar"), None, true).by(Owner::Dialogs).on(Window),
];

const fn k(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

const CMD_SHIFT: Modifiers = Modifiers::CMD.plus(Modifiers::SHIFT);
const CMD_ALT: Modifiers = Modifiers::CMD.plus(Modifiers::ALT);
const CTRL_CMD: Modifiers = Modifiers::CTRL.plus(Modifiers::CMD);

/// Second shortcuts known from Explorer and the browsers. Not editable; they stay active while the command keeps
/// its default shortcut (see `shortcuts_by_specificity`).
pub(crate) static ALIASES: LazyLock<Vec<(Cmd, KeyboardShortcut)>> = LazyLock::new(|| {
    // The views' first: F3 goes to the FSN view's next match while it has one, else to the filter (as in the
    // browsers' find bar).
    let views = crate::app::views::registry()
        .commands()
        .flat_map(|c| c.aliases.iter().map(move |&alias| (Cmd::ForView(c.cmd), alias)));
    let keyboard = keyboard();
    let own = match keyboard {
        Keyboard::Pc => PC_ALIASES,
        Keyboard::Mac => MAC_ALIASES,
    };
    let usual = views.chain(WINDOW_ALIASES.iter().copied()).map(|(cmd, pc)| (cmd, keyboard.default_for(pc)));
    usual.chain(own.iter().copied()).collect()
});

/// The window's own second shortcuts, as on a PC.
#[rustfmt::skip]
static WINDOW_ALIASES: &[(Cmd, KeyboardShortcut)] = &[
    (Cmd::CloseTab, k(Modifiers::CTRL, Key::F4)),
    (Cmd::Filter, k(Modifiers::CTRL, Key::E)),
    (Cmd::Filter, k(Modifiers::NONE, Key::F3)),
    (Cmd::QuickJump, k(Modifiers::CTRL, Key::K)),
    (Cmd::EnterAddress, k(Modifiers::NONE, Key::F4)),
    (Cmd::Refresh, k(Modifiers::CTRL, Key::R)),
    (Cmd::NextTab, k(Modifiers::CTRL, Key::PageDown)),
    (Cmd::PreviousTab, k(Modifiers::CTRL, Key::PageUp)),
    (Cmd::Redo, k(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Z)),
];

/// Second shortcuts of Linux and Windows only (Option+D types a character on a Mac).
static PC_ALIASES: &[(Cmd, KeyboardShortcut)] = &[(Cmd::EnterAddress, k(Modifiers::ALT, Key::D))];

/// Second shortcuts of the Mac only: the Finder's, and the keys commands have elsewhere.
#[rustfmt::skip]
static MAC_ALIASES: &[(Cmd, KeyboardShortcut)] = &[
    (Cmd::Back, k(Modifiers::CMD, Key::OpenBracket)),
    (Cmd::Forward, k(Modifiers::CMD, Key::CloseBracket)),
    (Cmd::Redo, k(Modifiers::CMD, Key::Y)),
    (Cmd::Refresh, k(Modifiers::NONE, Key::F5)),
    (Cmd::Properties, k(Modifiers::ALT, Key::Enter)),
    (Cmd::Delete, k(Modifiers::NONE, Key::Delete)),
    (Cmd::DeletePermanently, k(Modifiers::SHIFT, Key::Delete)),
];
