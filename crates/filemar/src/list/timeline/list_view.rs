//! The timeline behind [`ListView`].

use super::super::FileList;
use super::super::view::ListView;
use filemar_core::settings::ViewMode;
use gpui::Window;

pub(in crate::list) struct TimelineView;

impl ListView for TimelineView {
    fn enter(&self, list: &mut FileList, _: ViewMode) {
        list.timeline_entered();
    }

    /// Its folder scan keeps running and its towers stay.
    fn leave(&self, _: &mut FileList, _: &mut Window) {}
}
