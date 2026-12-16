//! The submenus of the menu bar's menus ([`Submenu`]): the command table names the one an entry stands in, the menus,
//! the palette and the shortcut settings word it.

use filemar_i18n::tr_mark;
use filemar_view::view_submenu::ViewSubmenu;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Submenu {
    /// File: new windows, tabs, folders, documents and shortcuts.
    New,
    /// File: where the selected folders open (tabs, a window, another program).
    OpenIn,
    /// File: which program opens the selection.
    OpenWith,
    /// Edit: in a compare view, every duplicate but the one a rule keeps.
    SelectDuplicates,
    /// Edit: the color of the selected folders.
    FolderColor,
    /// Edit: the user's tags (the menus build it from the tag list).
    Tags,
    /// View: the panes and the shelf.
    Panes,
    /// View: the groups of the command bar, each shown or hidden.
    CommandBar,
    /// View: comparing the two lists, how, and its options.
    Compare,
    /// View: the sort key, the direction, where folders go.
    SortBy,
    /// View: the groups of the details view.
    GroupBy,
    /// Tabs: one of the first tabs, or the last one.
    GoToTab,
    /// View: one the views name for their modes or commands.
    View(ViewSubmenu),
}

impl Submenu {
    /// Its name, a message id.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Submenu::New => tr_mark!("common.new"),
            Submenu::OpenIn => tr_mark!("menu.open_in"),
            Submenu::OpenWith => tr_mark!("app.open_with"),
            Submenu::SelectDuplicates => tr_mark!("cmd.select_duplicates"),
            Submenu::FolderColor => tr_mark!("common.folder_color"),
            Submenu::Tags => tr_mark!("common.tags"),
            Submenu::Panes => tr_mark!("cmd.panes"),
            Submenu::CommandBar => tr_mark!("common.command_bar"),
            Submenu::Compare => tr_mark!("cmd.compare"),
            Submenu::SortBy => tr_mark!("common.sort_by"),
            Submenu::GroupBy => tr_mark!("common.group_by"),
            Submenu::GoToTab => tr_mark!("cmd.go_tab"),
            Submenu::View(submenu) => submenu.label(),
        }
    }

    /// Its name in the UI language.
    pub(crate) fn text(self) -> &'static str {
        filemar_i18n::t(self.label())
    }
}
