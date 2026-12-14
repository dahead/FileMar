//! The command bar's groups ([`ToolbarGroup`]): the bar is a row of groups, each a run of buttons that belong
//! together, with a divider between two groups. The user shows and hides each group and collapses a shown one into a
//! single button with a menu of its buttons ([`ToolbarLayout`], [`GroupFold`]); when the bar's width is too small,
//! groups collapse by themselves in [`ToolbarGroup::GIVE_WAY`] order. What a group's buttons are and do is the
//! application's part.

use crate::navigation::Visibility;
use filemar_i18n::tr_mark;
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

    /// The groups that collapse by themselves when the bar's width is too small, the first first; the filter takes
    /// the free width and New is a single button, so neither of them is here.
    pub const GIVE_WAY: [ToolbarGroup; 8] = [
        ToolbarGroup::Arrange,
        ToolbarGroup::Zoom,
        ToolbarGroup::Edit,
        ToolbarGroup::CustomCommands,
        ToolbarGroup::Folder,
        ToolbarGroup::Panes,
        ToolbarGroup::Shell,
        ToolbarGroup::Program,
    ];

    /// The group's name (message id, translated with `t`).
    pub const fn title(self) -> &'static str {
        match self {
            ToolbarGroup::New => tr_mark!("toolbar.group_new"),
            ToolbarGroup::Edit => tr_mark!("toolbar.group_edit"),
            ToolbarGroup::Arrange => tr_mark!("toolbar.group_arrange"),
            ToolbarGroup::Zoom => tr_mark!("toolbar.group_zoom"),
            ToolbarGroup::CustomCommands => tr_mark!("toolbar.group_custom_commands"),
            ToolbarGroup::Filter => tr_mark!("toolbar.group_filter"),
            ToolbarGroup::Folder => tr_mark!("toolbar.group_folder"),
            ToolbarGroup::Panes => tr_mark!("toolbar.group_panes"),
            ToolbarGroup::Shell => tr_mark!("toolbar.group_shell"),
            ToolbarGroup::Program => tr_mark!("toolbar.group_program"),
        }
    }
}

/// Whether a shown group shows its buttons or is collapsed into one button with a menu of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupFold {
    Expanded,
    Collapsed,
}

impl GroupFold {
    pub fn toggled(self) -> Self {
        match self {
            GroupFold::Expanded => GroupFold::Collapsed,
            GroupFold::Collapsed => GroupFold::Expanded,
        }
    }
}

/// Which groups the command bar shows (every group but the ones the user hid) and which of them the user collapsed.
/// The groups keep the bar's order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolbarLayout {
    #[serde(deserialize_with = "known_groups")]
    hidden: Vec<ToolbarGroup>,
    #[serde(deserialize_with = "known_groups")]
    collapsed: Vec<ToolbarGroup>,
}

/// The stored groups this version knows, read by their serde names (an older or newer version may have others).
fn known_groups<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ToolbarGroup>, D::Error> {
    /// One stored entry: a group of this version, or anything else, skipped.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Known(ToolbarGroup),
        Other(serde::de::IgnoredAny),
    }
    let entries = Vec::<Entry>::deserialize(d)?;
    Ok(entries
        .into_iter()
        .filter_map(|e| match e {
            Entry::Known(group) => Some(group),
            Entry::Other(_) => None,
        })
        .collect())
}

impl ToolbarLayout {
    pub fn visibility(&self, group: ToolbarGroup) -> Visibility {
        if self.hidden.contains(&group) { Visibility::Hidden } else { Visibility::Shown }
    }

    pub fn set_visibility(&mut self, group: ToolbarGroup, visibility: Visibility) {
        self.hidden.retain(|&g| g != group);
        if visibility == Visibility::Hidden {
            self.hidden.push(group);
        }
    }

    /// Whether the user collapsed `group` (the bar may collapse it by itself, too, when its width is too small).
    pub fn fold(&self, group: ToolbarGroup) -> GroupFold {
        if self.collapsed.contains(&group) { GroupFold::Collapsed } else { GroupFold::Expanded }
    }

    pub fn set_fold(&mut self, group: ToolbarGroup, fold: GroupFold) {
        self.collapsed.retain(|&g| g != group);
        if fold == GroupFold::Collapsed {
            self.collapsed.push(group);
        }
    }
}
