//! What each group of the command bar holds ([`ToolbarContent`]): a group's buttons in their order
//! ([`ToolbarItem`]), the custom commands, or the filter; and the row the settings show ([`bar_slots`]): the shown
//! groups ([`ShownGroup`]) with their buttons ([`ToolStop`]), each expanded or collapsed into one button with a menu
//! of its buttons ([`GroupForm`]), and the filter's place, in order. The command bar draws that row and the keyboard
//! walks its buttons; this module only says what is in it.

use super::toolbar::ToolButton;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use filemar_core::custom_commands::CustomCommandId;
use filemar_core::navigation::Visibility;
use filemar_core::toolbar::{GroupFold, ToolbarGroup};
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_i18n::tr_mark;
use gpui::App;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// A button of the shown command bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToolStop {
    /// An item of a group.
    Item(ToolbarItem),
    /// The button of a custom command marked "Show as a button".
    Custom(CustomCommandId),
}

/// A place in the command bar's row.
pub(super) enum BarSlot {
    /// The filter's place: the filter while its group is shown, else its gap.
    Filter,
    /// A shown group.
    Group(ShownGroup),
}

/// A shown group as it stands in the bar.
pub(super) struct ShownGroup {
    pub(super) group: ToolbarGroup,
    pub(super) form: GroupForm,
    /// Its buttons in the bar (never none): its own buttons, or while collapsed the one button with their menu.
    pub(super) stops: Vec<ToolStop>,
}

/// Whether a shown group shows its buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GroupForm {
    /// Its buttons, and the group can collapse (it has more than one).
    Expanded,
    /// Its one button: it cannot collapse.
    Single,
    /// One button with a menu of its buttons.
    Collapsed(FoldCause),
}

/// Why a group is collapsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FoldCause {
    /// The user collapsed it.
    User,
    /// The bar's width is too small for its buttons.
    Room,
}

/// The buttons of `group` while it is shown and expanded (custom commands: the ones marked "Show as a button").
pub(super) fn group_stops(group: ToolbarGroup, cx: &App) -> Vec<ToolStop> {
    match content(group) {
        ToolbarContent::Filter => Vec::new(),
        ToolbarContent::Items(items) => items.iter().map(|&item| ToolStop::Item(item)).collect(),
        ToolbarContent::CustomCommands => {
            filemar_core::custom_commands::ready(&SettingsStore::read(cx).tools.custom_commands)
                .filter(|c| c.on_toolbar && c.call.program.is_some())
                .map(|c| ToolStop::Custom(c.id))
                .collect()
        }
    }
}

/// The command bar's row as the settings show it, in order: each shown group that has buttons, and the filter's
/// place; the groups in `room` are collapsed because the bar's width is too small.
pub(super) fn bar_slots(room: &[ToolbarGroup], cx: &App) -> Vec<BarSlot> {
    let layout = &SettingsStore::read(cx).layout.toolbar;
    ToolbarGroup::ALL
        .into_iter()
        .filter_map(|group| {
            if matches!(content(group), ToolbarContent::Filter) {
                return Some(BarSlot::Filter);
            }
            if layout.visibility(group) == Visibility::Hidden {
                return None;
            }
            let stops = group_stops(group, cx);
            let form = match stops.len() {
                0 => return None,
                1 => GroupForm::Single,
                _ if layout.fold(group) == GroupFold::Collapsed => GroupForm::Collapsed(FoldCause::User),
                _ if room.contains(&group) => GroupForm::Collapsed(FoldCause::Room),
                _ => GroupForm::Expanded,
            };
            let stops = match form {
                GroupForm::Collapsed(_) => vec![ToolStop::Item(ToolbarItem::Menu(ToolButton::Collapsed(group)))],
                GroupForm::Expanded | GroupForm::Single => stops,
            };
            Some(BarSlot::Group(ShownGroup { group, form, stops }))
        })
        .collect()
}

/// The shown command bar's buttons, left to right (the groups in `room` collapsed for the bar's width).
pub(super) fn stops(room: &[ToolbarGroup], cx: &App) -> Vec<ToolStop> {
    bar_slots(room, cx)
        .into_iter()
        .flat_map(|slot| match slot {
            BarSlot::Filter => Vec::new(),
            BarSlot::Group(group) => group.stops,
        })
        .collect()
}
