//! What each group of the command bar holds ([`ToolbarContent`]): a group's buttons in their order
//! ([`ToolbarItem`]), the custom commands, or the filter. The command bar draws a group by drawing its content;
//! this module only says what is in it.

use super::toolbar::ToolButton;
use crate::commands::Cmd;
use filemar_core::toolbar::ToolbarGroup;
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_i18n::tr_mark;

/// What a group shows.
#[derive(Clone, Copy)]
pub(super) enum ToolbarContent {
    /// These buttons, in this order.
    Items(&'static [ToolbarItem]),
    /// The custom commands marked "Show as a button", in the settings' order; none, and the group is not there.
    CustomCommands,
    /// The filter with its quick filter chips, as a whole.
    Filter,
}

/// A button of a group.
#[derive(Clone, Copy)]
pub(super) enum ToolbarItem {
    /// Runs a command of the registry.
    Run(ToolbarCommand),
    /// Opens a drop-down menu.
    Menu(ToolButton),
    /// Takes the zoom back to the size the view starts with, and shows the view's zoom level where it has one.
    ZoomReset,
    /// Saves or forgets the shown folder's view, and shows which of the two a click does.
    FolderView,
    /// Shows or hides the shell, whatever has the keyboard.
    Shell,
    /// The shelf's button with its flyout.
    Shelf,
}

/// A button that runs a command: icon, enabled and checked state are the command's.
#[derive(Clone, Copy)]
pub(super) struct ToolbarCommand {
    /// The button's element id.
    pub(super) id: &'static str,
    pub(super) cmd: Cmd,
    /// The tooltip's text as a message id where the button has a name of its own; `None`: the command's label.
    pub(super) tip: Option<&'static str>,
}

/// A button for `cmd` with the command's label as its tooltip.
const fn run(id: &'static str, cmd: Cmd) -> ToolbarItem {
    ToolbarItem::Run(ToolbarCommand { id, cmd, tip: None })
}

/// A button for `cmd` with the tooltip `tip` (a message id).
const fn run_as(id: &'static str, cmd: Cmd, tip: &'static str) -> ToolbarItem {
    ToolbarItem::Run(ToolbarCommand { id, cmd, tip: Some(tip) })
}

const NEW: &[ToolbarItem] = &[ToolbarItem::Menu(ToolButton::New)];
const EDIT: &[ToolbarItem] = &[
    run("cut", Cmd::Cut),
    run("copy", Cmd::Copy),
    run("paste", Cmd::Paste),
    run("rename", Cmd::Rename),
    run("delete", Cmd::Delete),
];
const ARRANGE: &[ToolbarItem] =
    &[ToolbarItem::Menu(ToolButton::Sort), ToolbarItem::Menu(ToolButton::Group), ToolbarItem::Menu(ToolButton::View)];
const ZOOM: &[ToolbarItem] = &[
    run("zoom_out", Cmd::Zoom(ZoomChange::Step(ZoomStep::Out))),
    ToolbarItem::ZoomReset,
    run("zoom_in", Cmd::Zoom(ZoomChange::Step(ZoomStep::In))),
];
const FOLDER: &[ToolbarItem] = &[
    ToolbarItem::FolderView,
    run_as("favorite", Cmd::ToggleFavorite, tr_mark!("common.add_favorites")),
    run_as("hidden", Cmd::HiddenItems, tr_mark!("toolbar.show_hidden_items")),
    run("thumbnails_ahead", Cmd::ThumbnailsAhead),
];
const PANES: &[ToolbarItem] = &[
    run_as("nav_pane", Cmd::Sidebar, tr_mark!("common.navigation_pane")),
    run_as("preview_pane", Cmd::PreviewPane, tr_mark!("common.preview_pane")),
    run_as("command_bar", Cmd::CommandBar, tr_mark!("common.command_bar")),
];
const SHELL: &[ToolbarItem] = &[ToolbarItem::Shell, ToolbarItem::Menu(ToolButton::ShellMenu)];
const PROGRAM: &[ToolbarItem] = &[ToolbarItem::Shelf, run_as("settings", Cmd::Settings, tr_mark!("toolbar.settings"))];

/// What `group` holds.
pub(super) fn content(group: ToolbarGroup) -> ToolbarContent {
    match group {
        ToolbarGroup::New => ToolbarContent::Items(NEW),
        ToolbarGroup::Edit => ToolbarContent::Items(EDIT),
        ToolbarGroup::Arrange => ToolbarContent::Items(ARRANGE),
        ToolbarGroup::Zoom => ToolbarContent::Items(ZOOM),
        ToolbarGroup::CustomCommands => ToolbarContent::CustomCommands,
        ToolbarGroup::Filter => ToolbarContent::Filter,
        ToolbarGroup::Folder => ToolbarContent::Items(FOLDER),
        ToolbarGroup::Panes => ToolbarContent::Items(PANES),
        ToolbarGroup::Shell => ToolbarContent::Items(SHELL),
        ToolbarGroup::Program => ToolbarContent::Items(PROGRAM),
    }
}
