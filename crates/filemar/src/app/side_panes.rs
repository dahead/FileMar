//! The window's side panes as one group: the navigation pane on the left, and the preview pane and the shelf, which
//! share the right column (its width and splitter). The window routes each pane's commands to its part; drawing the
//! right column (`side_column.rs`) decides which of the two takes its height.

use super::Root;
use super::nav_pane::NavPane;
use super::part::WinRead;
use super::preview::PreviewPart;
use super::shelf::ShelfPart;
use super::side_column::SideColumn;
use filemar_core::session::WindowSession;
use gpui::{Context, Window};

pub(super) struct SidePanes {
    /// The navigation pane (`nav_pane.rs`).
    pane: NavPane,
    /// Preview pane and quick look (`preview.rs`).
    preview: PreviewPart,
    /// The shelf's button, flyout, drop zone and flights (`shelf/`).
    shelf: ShelfPart,
    /// The right column's width and splitter drags (`side_column.rs`).
    column: SideColumn,
}

impl SidePanes {
    // Reads for rendering and the window's own questions; every change goes through `Root::with_part`.
    pub(super) fn pane(&self) -> &NavPane {
        &self.pane
    }

    pub(super) fn preview(&self) -> &PreviewPart {
        &self.preview
    }

    pub(super) fn shelf(&self) -> &ShelfPart {
        &self.shelf
    }

    pub(super) fn column(&self) -> &SideColumn {
        &self.column
    }

    pub(super) fn new(session: &WindowSession, window: &mut Window, cx: &mut Context<super::Root>) -> Self {
        SidePanes {
            pane: NavPane::new(session, cx),
            preview: PreviewPart::new(window, cx),
            shelf: ShelfPart::new(cx),
            column: Default::default(),
        }
    }
}

/// The preview part, for [`Root::with_part`].
pub(super) fn preview_at(root: &mut Root) -> (&mut PreviewPart, WinRead<'_>) {
    let facts = root.facts();
    let panes = &mut root.panes;
    (&mut panes.preview, WinRead::of(&root.workspace, &root.link, &panes.pane, facts))
}

/// The shelf part, for [`Root::with_part`].
pub(super) fn shelf_at(root: &mut Root) -> (&mut ShelfPart, WinRead<'_>) {
    let facts = root.facts();
    let panes = &mut root.panes;
    (&mut panes.shelf, WinRead::of(&root.workspace, &root.link, &panes.pane, facts))
}

/// The navigation pane part, for [`Root::with_part`]; it reads its own row instead of [`WinRead::picked`]'s.
pub(super) fn pane_at(root: &mut Root) -> (&mut NavPane, WinRead<'_>) {
    let facts = root.facts();
    (&mut root.panes.pane, WinRead::new(Some(&root.workspace.tabs), root.link.id(), None, facts))
}

/// The right column's width and splitter drags, for [`Root::with_part`] (no commands of its own).
pub(super) fn column_at(root: &mut Root) -> (&mut SideColumn, WinRead<'_>) {
    let facts = root.facts();
    let panes = &mut root.panes;
    (&mut panes.column, WinRead::of(&root.workspace, &root.link, &panes.pane, facts))
}
