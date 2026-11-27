//! The first-person view behind [`ListView`].

use super::super::FileList;
use super::super::view::ListView;
use filemar_core::settings::ViewMode;
use gpui::Window;

pub(in crate::list) struct FpsView;

impl ListView for FpsView {
    fn enter(&self, list: &mut FileList, from: ViewMode) {
        list.fps_entered(from);
    }

    /// Lets the pointer go and drops the frame image; the counts scan keeps running.
    fn leave(&self, list: &mut FileList, window: &mut Window) {
        list.fps_release(window);
    }
}
