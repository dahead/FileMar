//! The calendar behind [`ListView`].

use super::super::FileList;
use super::super::view::ListView;
use filemar_core::settings::ViewMode;
use gpui::Window;

pub(in crate::list) struct CalendarView;

impl ListView for CalendarView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Stops the walk of the disk; the table stays.
    fn leave(&self, list: &mut FileList, _: &mut Window) {
        list.calendar_leave();
    }
}
