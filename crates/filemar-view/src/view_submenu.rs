//! The View menu's submenus the views put their modes and commands in ([`ViewSubmenu`]): named by the views, worded
//! by the menus.

use filemar_i18n::tr_mark;

/// A submenu of the View menu holding views' modes or a view's commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewSubmenu {
    /// The views to walk or travel through a folder in.
    ExploreViews,
    /// The views that chart the items by their data (sizes, times).
    DataViews,
    /// The date the calendar counts the items by.
    CalendarDate,
}

impl ViewSubmenu {
    /// Its name, a message id.
    pub fn label(self) -> &'static str {
        match self {
            ViewSubmenu::ExploreViews => tr_mark!("cmd.explore_views"),
            ViewSubmenu::DataViews => tr_mark!("cmd.data_views"),
            ViewSubmenu::CalendarDate => tr_mark!("cmd.calendar_date"),
        }
    }
}
