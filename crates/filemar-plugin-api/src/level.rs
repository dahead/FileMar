//! What filemar offers around a level of the plugin's root, in the Rust SDK (API 0.9, [`crate::abi::level`]):
//! profiles with filemar's commands, the commands the plugin takes over and the plugin's items, and menus of the
//! plugin's own with the entries shown in them.

use crate::View;
use crate::abi::{self, FmMenu, FmProfile, FmStr, FmStrList, FmTakeover};
use crate::node::{flag, strs};

/// How the children of a container are shown and what filemar offers around them
/// ([`crate::Host::register_profile`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Profile<'a> {
    pub id: &'a str,
    /// Ids of the plugin's fields: the columns after the label, in this order. A node's values follow it.
    pub fields: &'a [&'a str],
    /// What a list sorts by on the first show: one of `fields` or [`crate::abi::SORT_BY_LABEL`]; empty: the
    /// list's sort stays.
    pub sort: &'a str,
    pub descending: bool,
    /// One of `fields` to group by on that first show; empty: the list's grouping stays.
    pub group_by: &'a str,
    /// The view on that first show; `None`: the list's.
    pub view: Option<View>,
    /// A column "Type" shows the label of each node's type.
    pub type_column: bool,
    /// A column "Location" shows where a node with a chain lies.
    pub location_column: bool,
    /// The status bar counts the nodes and the selected ones.
    pub counts: bool,
    /// filemar's commands offered in the level (`"Copy"`, `"View(Details)"`, as [`crate::Host::commands`] lists
    /// them); the other commands about the level and its nodes are hidden there. [`crate::files::COMMANDS`] are
    /// those of a file manager.
    pub commands: &'a [&'a str],
    /// filemar's commands that run commands of the plugin in the level.
    pub takeovers: &'a [Takeover<'a>],
    /// Ids of the plugin's buttons shown in the command bar in the level, and only there.
    pub buttons: &'a [&'a str],
    /// Ids of the plugin's menu bar entries shown in the level, and only there.
    pub menu_bar_items: &'a [&'a str],
    /// Ids of the plugin's entries of the background's context menu shown in the level, and only there.
    pub background_items: &'a [&'a str],
    /// Ids of the plugin's status bar items shown in the level, and only there.
    pub status_items: &'a [&'a str],
    /// Ids of the plugin's surfaces shown in the level ([`crate::Surface`] with `targets.roots`): its views,
    /// pages of the preview pane and panes of the navigation pane. A level whose `commands` name none of filemar's
    /// views (`"View(Details)"`, …) shows the first view named here.
    pub surfaces: &'a [&'a str],
}

/// One of filemar's commands that runs one of the plugin's commands in the levels of a profile; see
/// [`crate::abi::FmTakeover`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Takeover<'a> {
    /// Id of filemar's command (`"NewFolder"`, `"Delete"`).
    pub command: &'a str,
    /// Id of the plugin's command run in its place.
    pub run: &'a str,
    /// Its title in the level (`"New share"`); empty: filemar's.
    pub title: &'a str,
}

impl Profile<'_> {
    /// Calls `f` with the profile as the ABI's struct.
    pub(crate) fn with_abi<R>(&self, f: impl FnOnce(&FmProfile) -> R) -> R {
        let (fields, commands, buttons) = (strs(self.fields), strs(self.commands), strs(self.buttons));
        let (menu_bar_items, background_items) = (strs(self.menu_bar_items), strs(self.background_items));
        let (status_items, surfaces) = (strs(self.status_items), strs(self.surfaces));
        let takeovers: Vec<FmTakeover> = self
            .takeovers
            .iter()
            .map(|t| FmTakeover {
                size: size_of::<FmTakeover>(),
                command: FmStr::new(t.command),
                run: FmStr::new(t.run),
                title: FmStr::new(t.title),
            })
            .collect();
        let flags = flag(self.type_column, abi::PROFILE_TYPE)
            | flag(self.location_column, abi::PROFILE_LOCATION)
            | flag(self.counts, abi::PROFILE_COUNTS);
        f(&FmProfile {
            size: size_of::<FmProfile>(),
            id: FmStr::new(self.id),
            fields: FmStrList::new(&fields),
            sort: FmStr::new(self.sort),
            sort_order: if self.descending { abi::SORT_DESCENDING } else { abi::SORT_ASCENDING },
            group_by: FmStr::new(self.group_by),
            view: self.view.map_or(abi::VIEW_DEFAULT, |v| v as u32),
            flags,
            commands: FmStrList::new(&commands),
            takeovers: takeovers.as_ptr(),
            takeover_count: takeovers.len(),
            buttons: FmStrList::new(&buttons),
            menu_bar_items: FmStrList::new(&menu_bar_items),
            background_items: FmStrList::new(&background_items),
            status_items: FmStrList::new(&status_items),
            surfaces: FmStrList::new(&surfaces),
        })
    }
}

/// A menu of the plugin's own: a submenu where entries name it as their parent, or a button's drop-down
/// ([`crate::Host::register_menu`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Menu<'a> {
    pub id: &'a str,
    /// Its text, in filemar's language.
    pub title: &'a str,
    /// Id of another of the plugin's menus it is shown in; empty: the place of its entries.
    pub parent: &'a str,
}

impl Menu<'_> {
    pub(crate) fn to_abi(self) -> FmMenu {
        FmMenu {
            size: size_of::<FmMenu>(),
            id: FmStr::new(self.id),
            title: FmStr::new(self.title),
            parent: FmStr::new(self.parent),
        }
    }
}

/// A menu entry that runs one of the plugin's commands ([`crate::Host::register_menu_entry`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuEntry<'a> {
    pub id: &'a str,
    /// Id of one of the plugin's commands; its title is the entry's text.
    pub command: &'a str,
    /// Id of one of the plugin's menus the entry is shown in; empty: the place itself.
    pub parent: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_carries_its_flags_lists_and_takeovers() {
        let takeovers = [Takeover { command: "NewFolder", run: "new-share", title: "New share" }];
        let profile = Profile {
            id: "p",
            fields: &["rows"],
            descending: true,
            location_column: true,
            counts: true,
            commands: &["Copy", "Refresh"],
            takeovers: &takeovers,
            buttons: &["b"],
            ..Profile::default()
        };
        let seen = profile.with_abi(|raw| {
            // SAFETY: the array and its strings live for the closure.
            let run = unsafe { (*raw.takeovers).run.as_str() }.ok().map(str::to_owned);
            (raw.fields.len, raw.sort_order, raw.flags, raw.commands.len, raw.takeover_count, run, raw.buttons.len)
        });
        let flags = abi::PROFILE_LOCATION | abi::PROFILE_COUNTS;
        assert_eq!(seen, (1, abi::SORT_DESCENDING, flags, 2, 1, Some("new-share".to_owned()), 1));
        assert_eq!(Profile::default().with_abi(|raw| (raw.view, raw.takeover_count)), (abi::VIEW_DEFAULT, 0));
    }
}
