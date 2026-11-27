//! The library behind [`ListView`].

use super::super::FileList;
use super::super::view::ListView;
use filemar_core::settings::ViewMode;
use gpui::Window;

pub(in crate::list) struct LibraryView;

impl ListView for LibraryView {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    /// Shelves being read keep reading and the read ones stay.
    fn leave(&self, _: &mut FileList, _: &mut Window) {}
}
