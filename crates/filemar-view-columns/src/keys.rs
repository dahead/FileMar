//! The keys of the column view: Left goes to the parent folder, where the list selects the folder left; Right goes
//! into the folder under the cursor, where the cursor then goes to the first item; Esc lets the item picked in a side
//! column go. Every other key is the list's.

use super::Columns;
use filemar_core::keys::Key;
use filemar_ui_base::keys::Pressed;
use filemar_view::view_cx::{ListRequest, ViewMut};
use filemar_view::view_roles::KeyUse;
use gpui::Keystroke;

impl Columns {
    pub(crate) fn key_pressed(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke) -> KeyUse {
        if ks.modifiers.modified() {
            return KeyUse::ListKeys;
        }
        match Key::of(ks) {
            Some(Key::ArrowLeft) => {
                vcx.request(ListRequest::EndTypeAhead);
                vcx.request(ListRequest::GoUp);
                KeyUse::Used
            }
            Some(Key::ArrowRight) => {
                let folder = vcx.core.sel().cursor().filter(|&item| vcx.core.listing().item(item).is_dir());
                let Some(place) = folder.and_then(|item| vcx.item_place(item)) else { return KeyUse::ListKeys };
                self.enter_first = Some(place.to_path());
                vcx.request(ListRequest::EndTypeAhead);
                vcx.request(ListRequest::Navigate { place, reselect: None });
                KeyUse::Used
            }
            Some(Key::Escape) if self.sides.drop_pick() => {
                vcx.notify();
                KeyUse::Used
            }
            _ => KeyUse::ListKeys,
        }
    }
}
