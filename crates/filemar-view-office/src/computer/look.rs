//! How the pages on the computer's screen look ([`Look`]): light, or dark while the room is.

use crate::editor::parts::Inks;
use crate::room::Brightness;
use filemar_ui_base::color::{hex, hex_alpha};
use gpui::Rgba;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Look {
    Light,
    Dark,
}

/// The colors of the pages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Colors {
    pub(super) page: Rgba,
    /// What lies on the page, a message for example.
    pub(super) card: Rgba,
    pub(super) card_edge: Rgba,
    /// Between the parts of a page.
    pub(super) line: Rgba,
    /// The ground of a row that is selected, and of one under the pointer.
    pub(super) selected: Rgba,
    pub(super) row_hover: Rgba,
    pub(super) file: Rgba,
    pub(super) folder: Rgba,
    /// What went wrong.
    pub(super) problem: Rgba,
    /// A button that stands out less than the one beside it, and under the pointer.
    pub(super) plain_button: Rgba,
    pub(super) plain_button_hover: Rgba,
    pub(super) inks: Inks,
}

const LIGHT: Colors = Colors {
    page: hex(0xF6F6F4),
    card: hex(0xFFFFFF),
    card_edge: hex_alpha(0x000000, 0.12),
    line: hex_alpha(0x000000, 0.1),
    selected: hex(0xCFE0F5),
    row_hover: hex_alpha(0x000000, 0.05),
    file: hex(0x6B7480),
    folder: hex(0xD29A35),
    problem: hex(0xC42B1C),
    plain_button: hex(0xDFE2E6),
    plain_button_hover: hex(0xCFD4DA),
    inks: Inks {
        ink: hex(0x23262B),
        soft: hex(0x6B7480),
        free: hex(0x8A93A0),
        today: hex(0xC93430),
        hover: hex_alpha(0x000000, 0.06),
        chosen: hex_alpha(0x000000, 0.13),
        on_chosen: hex(0x23262B),
    },
};

const DARK: Colors = Colors {
    page: hex(0x1D2127),
    card: hex(0x272C34),
    card_edge: hex_alpha(0xFFFFFF, 0.1),
    line: hex_alpha(0xFFFFFF, 0.1),
    selected: hex(0x2C4766),
    row_hover: hex_alpha(0xFFFFFF, 0.06),
    file: hex(0x9AA4B1),
    folder: hex(0xD9A648),
    problem: hex(0xFF8A7A),
    plain_button: hex(0x3A414B),
    plain_button_hover: hex(0x48505C),
    inks: Inks {
        ink: hex(0xD9DEE5),
        soft: hex(0x98A2AF),
        free: hex(0x7C8693),
        today: hex(0xFF7D6E),
        hover: hex_alpha(0xFFFFFF, 0.08),
        chosen: hex_alpha(0xFFFFFF, 0.17),
        on_chosen: hex(0xD9DEE5),
    },
};

impl Look {
    /// The one that suits the room.
    pub(super) fn in_room(brightness: Brightness) -> Look {
        match brightness {
            Brightness::Lit => Look::Light,
            Brightness::Dark => Look::Dark,
        }
    }

    pub(super) fn colors(self) -> &'static Colors {
        match self {
            Look::Light => &LIGHT,
            Look::Dark => &DARK,
        }
    }
}
