//! The landscape and FSN view behind [`ListView`].

use super::super::FileList;
use super::super::view::ListView;
use filemar_core::settings::ViewMode;
use gpui::Window;

pub(in crate::list) struct ScapeView;

impl ListView for ScapeView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Its scan keeps running and its scene stays: switching back shows it at once.
    fn leave(&self, _: &mut FileList, _: &mut Window) {}
}
