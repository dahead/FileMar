//! The metro map behind [`ListView`].

use super::super::FileList;
use super::super::view::ListView;
use filemar_core::settings::ViewMode;
use gpui::Window;

pub(in crate::list) struct MetroView;

impl ListView for MetroView {
    fn enter(&self, list: &mut FileList, _: ViewMode) {
        list.metro_entered();
    }

    /// Its tree scan keeps running and its map stays.
    fn leave(&self, _: &mut FileList, _: &mut Window) {}
}
