//! The draw order of what lies above the window's content ([`Layer`]): dialogs stacked on each other, and popups
//! stacked on the window or on a dialog. A popup opened from something lies on that thing's layer's
//! [`Layer::popup`], so a drop-down in a dialog lies over the dialog and a submenu over its menu.

use gpui::{Deferred, IntoElement, deferred};

/// Where something lies among the window's content, its dialogs and its popups; a later layer is drawn over an
/// earlier one. Every popup of a dialog lies over that dialog and under the next dialog on top of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Layer {
    // The field order is the draw order: dialogs first, then the popups on the topmost dialog.
    /// Dialogs under and on this layer.
    dialogs: u16,
    /// Popups stacked on the topmost of those dialogs (or on the window) up to this layer.
    popups: u16,
}

/// Room in GPUI's deferred draw order for the popups on one dialog.
const POPUPS_PER_DIALOG: usize = u16::MAX as usize + 1;

impl Layer {
    /// The window's own content.
    pub const WINDOW: Layer = Layer {
        dialogs: 0,
        popups: 0,
    };

    /// The layer of a popup opened from this layer.
    pub fn popup(self) -> Layer {
        Layer {
            dialogs: self.dialogs,
            popups: self
                .popups
                .checked_add(1)
                .expect("popups nest far less deep"),
        }
    }

    /// The layer of a dialog opened from this layer: over it and over all its popups.
    pub fn dialog(self) -> Layer {
        Layer {
            dialogs: self
                .dialogs
                .checked_add(1)
                .expect("dialogs nest far less deep"),
            popups: 0,
        }
    }

    /// `element` drawn on this layer, after the window's content; for an element placed by itself, such as a
    /// dialog's backdrop over the whole window. A popup placed beside or at something is a [`crate::popup`].
    pub fn deferred(self, element: impl IntoElement) -> Deferred {
        deferred(element).with_priority(self.priority())
    }

    /// The layer's place in GPUI's deferred draw order.
    pub(crate) fn priority(self) -> usize {
        usize::from(self.dialogs) * POPUPS_PER_DIALOG + usize::from(self.popups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popup_lies_over_what_opened_it() {
        let menu = Layer::WINDOW.popup();
        assert!(menu.popup().priority() > menu.priority());
        assert!(menu.priority() > Layer::WINDOW.priority());
    }

    #[test]
    fn a_dialog_lies_over_every_popup_of_the_window() {
        let deep = Layer::WINDOW.popup().popup().popup();
        let dialog = Layer::WINDOW.dialog();
        assert!(dialog.priority() > deep.priority());
        assert!(dialog > deep);
    }

    #[test]
    fn a_popup_in_a_dialog_lies_over_the_dialog_and_under_the_next_dialog() {
        let dialog = Layer::WINDOW.dialog();
        let drop_down = dialog.popup();
        let next = drop_down.dialog();
        assert!(drop_down.priority() > dialog.priority());
        assert!(next.priority() > drop_down.priority());
        assert_eq!(next, dialog.dialog());
    }
}
