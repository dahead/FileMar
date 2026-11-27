//! The platformer behind [`ListView`].

use super::super::FileList;
use super::super::view::ListView;
use filemar_core::settings::ViewMode;
use gpui::Window;

pub(in crate::list) struct PlatView;

impl ListView for PlatView {
    fn enter(&self, list: &mut FileList, from: ViewMode) {
        list.plat_entered(from);
    }

    /// Drops the frame image and the held keys; the folder scan keeps running.
    fn leave(&self, list: &mut FileList, window: &mut Window) {
        list.plat_release(window);
    }
}
