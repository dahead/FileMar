//! The window's bars as one group: the frame (title bar, tab bar, full screen), the menus, the status bar, the
//! command palette, and the bars' cached views (made at the first render, `parts.rs`). The window routes each bar's
//! commands to its part; the group answers what concerns all of them.

use super::Root;
use super::frame::Frame;
use super::menus::Menus;
use super::palette::PalettePart;
use super::parts::{Kind, Parts};
use super::status_bar::StatusBar;
use gpui::{AnyElement, Context};

pub(super) struct Bars {
    /// The window's frame: geometry, full screen, title, the tab bar's small dialogs, the UI font (`frame.rs`).
    frame: Frame,
    /// The popup menu, the menu bar's state and the command bar's drop-downs (`menus.rs`).
    menus: Menus,
    /// The status bar (`status_bar.rs`).
    status: StatusBar,
    /// The open command palette / quick jump (`palette.rs`).
    palette: PalettePart,
    /// The bars as cached views, made at the first render (`parts.rs`).
    views: Option<Parts>,
}

impl Bars {
    // Reads for rendering and the window's own questions; every change goes through `Root::with_part`.
    pub(super) fn frame(&self) -> &Frame {
        &self.frame
    }

    pub(super) fn menus(&self) -> &Menus {
        &self.menus
    }

    pub(super) fn status(&self) -> &StatusBar {
        &self.status
    }

    pub(super) fn palette(&self) -> &PalettePart {
        &self.palette
    }

    pub(super) fn new(frame: Frame) -> Self {
        Bars { frame, menus: Default::default(), status: Default::default(), palette: Default::default(), views: None }
    }

    /// Whether a menu or the palette lies over the window's content (the preview pane's native host hides then).
    pub(super) fn cover_content(&self) -> bool {
        self.menus.covers() || self.palette.is_open()
    }

    /// The cached view of bar `kind`, made with the others at the first call (the navigation pane `sidebar_width`
    /// wide).
    pub(super) fn view(&mut self, kind: Kind, sidebar_width: f32, cx: &mut Context<Root>) -> AnyElement {
        self.views.get_or_insert_with(|| Parts::new(cx)).element(kind, sidebar_width)
    }

    /// The window is gone: the popups hold the window's root in their closures while it holds them.
    pub(super) fn close_all(&mut self) {
        self.menus.close_all();
        self.palette.close();
    }
}

super::part::part_at!(
    /// The frame part, for [`Root::with_part`](super::Root::with_part).
    frame_at: Frame = bars.frame
);

super::part::part_at!(
    /// The menus part, for [`Root::with_part`](super::Root::with_part).
    menus_at: Menus = bars.menus
);

super::part::part_at!(
    /// The status bar part, for [`Root::with_part`](super::Root::with_part).
    status_at: StatusBar = bars.status
);

super::part::part_at!(
    /// The palette part, for [`Root::with_part`](super::Root::with_part).
    palette_at: PalettePart = bars.palette
);
