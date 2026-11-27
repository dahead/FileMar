//! The icicle, treemap and sunburst behind [`ListView`].

use super::super::FileList;
use super::super::view::ListView;
use filemar_core::settings::ViewMode;
use gpui::Window;

pub(in crate::list) struct SpaceView;

impl ListView for SpaceView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Stops the walk of the disk; the tree stays.
    fn leave(&self, list: &mut FileList, _: &mut Window) {
        list.space_leave();
    }
}
