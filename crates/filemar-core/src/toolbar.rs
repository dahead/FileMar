//! The command bar's groups ([`ToolbarGroup`]): the bar is a row of groups, each a run of buttons that belong
//! together, with a divider between two groups. What a group's buttons are and do is the application's part.

use serde::{Deserialize, Serialize};

/// A group of the command bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolbarGroup {
    /// The New button with its menu.
    New,
    /// Cut, copy, paste, rename, delete.
    Edit,
    /// The Sort, Group by and View buttons with their menus.
    Arrange,
    /// Smaller, standard size, larger.
    Zoom,
    /// The custom commands marked "Show as a button".
    CustomCommands,
    /// The filter with its quick filter chips. It takes the bar's free width: the groups before it stand at the
    /// left edge, the ones after it at the right edge.
    Filter,
    /// The shown folder: save its view, favorite, hidden items.
    Folder,
    /// The toggles of navigation pane, preview pane and command bar.
    Panes,
    /// The shell button and its menu.
    Shell,
    /// The shelf and the settings.
    Program,
}

impl ToolbarGroup {
    /// Every group, in the bar's order.
    pub const ALL: [ToolbarGroup; 10] = [
        ToolbarGroup::New,
        ToolbarGroup::Edit,
        ToolbarGroup::Arrange,
        ToolbarGroup::Zoom,
        ToolbarGroup::CustomCommands,
        ToolbarGroup::Filter,
        ToolbarGroup::Folder,
        ToolbarGroup::Panes,
        ToolbarGroup::Shell,
        ToolbarGroup::Program,
    ];
}
