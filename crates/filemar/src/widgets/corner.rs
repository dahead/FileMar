//! The buttons in the upper corner of a dialog ([`Corner`]): the one that closes it and, for dialogs the user can
//! make larger, the one that maximizes it ([`CornerButton`]). The corner places and draws them; what a click does
//! and what the tooltip says is the caller's. A look has its own buttons there, or the system's: in the corner where
//! the system closes its windows, drawn by maynard the way the system draws them. [`mark`] is the symbol a look's own button shows, in a dialog as in the
//! window's title bar.

use crate::glyphs::{Glyph, glyph};
use filemar_ui_base::theme::Palette;
use filemar_ui_base::theme::look::{
    CaptionMarks, CaptionPlace, DressControl as _, OwnCorner, Part, State, WindowButtons,
};
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, Div, ElementId, InteractiveElement as _, ParentElement as _, Stateful, Styled as _, SystemWindowButtons,
    WindowButton, WindowButtonLook, WindowButtonMetrics, WindowButtonSide, div, prelude::FluentBuilder as _, px,
};

/// What a look's own button for `button` shows; `maximized`: what it belongs to is. `None`: its box is empty.
pub(crate) fn mark(marks: CaptionMarks, button: WindowButton, maximized: bool) -> Option<Glyph> {
    match (marks, button) {
        (CaptionMarks::Symbols, WindowButton::Minimize) => Some(Glyph::Minimize),
        (CaptionMarks::Symbols, WindowButton::Maximize) if maximized => Some(Glyph::Restore),
        (CaptionMarks::Symbols, WindowButton::Maximize) => Some(Glyph::Maximize),
        (CaptionMarks::Symbols, WindowButton::Close) => Some(Glyph::Close),
        (CaptionMarks::Boxes, WindowButton::Minimize) => Some(Glyph::FoldBox),
        (CaptionMarks::Boxes, WindowButton::Maximize) => Some(Glyph::ZoomBox),
        (CaptionMarks::Boxes, WindowButton::Close) => None,
    }
}

/// A button a dialog can have in its corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CornerButton {
    Close,
    Maximize,
}

impl CornerButton {
    /// The button of a window it is like.
    fn of_window(self) -> WindowButton {
        match self {
            CornerButton::Close => WindowButton::Close,
            CornerButton::Maximize => WindowButton::Maximize,
        }
    }

    /// The part its button is in a look.
    fn part(self) -> Part {
        match self {
            CornerButton::Close => Part::DialogClose,
            CornerButton::Maximize => Part::DialogMaximize,
        }
    }
}

/// The buttons in a dialog's upper corner, as the chosen look has them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Corner {
    /// The look's own; `title_bar`: height of the title bar they lie in, 0 for none.
    Look { form: OwnCorner, marks: CaptionMarks, title_bar: f32 },
    /// The system's, in a strip `bar` high whose upper edge lies `top` below the dialog's.
    System { buttons: SystemWindowButtons, bar: f32, top: f32, title_bar: f32 },
}

impl Corner {
    /// Space between the button that closes a dialog and the one beside it.
    const BESIDE_CLOSE: f32 = 4.0;
    /// Space the first line of a dialog keeps between two buttons it leaves room for.
    const BETWEEN_TAKEN: f32 = 8.0;

    /// The dialog's own border, inside which its children are placed.
    const BORDER: f32 = 1.0;
    /// Every button a dialog can have. The system's buttons keep their places among these, whichever a dialog
    /// has, so the one that closes lies in the same place in all dialogs.
    const ALL: [WindowButton; 2] = [WindowButton::Maximize, WindowButton::Close];

    pub(crate) fn of(p: &Palette, cx: &App) -> Self {
        let sizes = p.look.sizes();
        let title_bar = sizes.dialog.title_bar;
        match sizes.buttons {
            WindowButtons::Own { caption, corner } => Corner::Look { form: corner, marks: caption.marks, title_bar },
            // In the title bar, or else in the dialog's padding, inside its border.
            WindowButtons::System if title_bar > 0.0 => {
                Corner::System { buttons: cx.window_buttons(), bar: title_bar, top: -title_bar, title_bar }
            }
            WindowButtons::System => Corner::System {
                buttons: cx.window_buttons(),
                bar: f32::from(m::DIALOG_PADDING) - Self::BORDER,
                top: Self::BORDER,
                title_bar,
            },
        }
    }

    /// The sizes of the system's buttons in a strip `bar` high.
    fn metrics(buttons: SystemWindowButtons, bar: f32) -> WindowButtonMetrics {
        buttons.manner.metrics(px(bar))
    }

    /// `button` in its place in the corner of a dialog, with its symbol; `maximized`: the dialog is.
    pub(crate) fn button(
        self,
        id: impl Into<ElementId>,
        button: CornerButton,
        maximized: bool,
        p: &Palette,
    ) -> Stateful<Div> {
        match self {
            Corner::System { buttons, bar, top, .. } => {
                let metrics = Self::metrics(buttons, bar);
                let corner = buttons.in_dialog(&Self::ALL);
                let (width, height) = (f32::from(metrics.button.width), f32::from(metrics.button.height));
                // How many buttons lie between this one and the dialog's side.
                let before = corner.buttons.iter().position(|b| *b == button.of_window()).unwrap_or(0);
                let outside = match corner.side {
                    WindowButtonSide::Left => before,
                    WindowButtonSide::Right => corner.buttons.len() - 1 - before,
                };
                let from_side =
                    Self::BORDER + f32::from(metrics.edge) + outside as f32 * (width + f32::from(metrics.gap));
                let radius = (p.overlay_radius() - Self::BORDER).max(0.0);
                let look = WindowButtonLook {
                    ink: p.text_secondary.into(),
                    height: px(bar),
                    maximized,
                    active: true,
                    in_corner: (outside == 0 && top > 0.0).then_some((corner.side, px(radius))),
                };
                gpui::window_button_row(buttons.manner, px(bar))
                    .id(id)
                    .absolute()
                    .top(px(top + (bar - height) / 2.0))
                    .map(|d| match corner.side {
                        WindowButtonSide::Left => d.left(px(from_side)),
                        WindowButtonSide::Right => d.right(px(from_side)),
                    })
                    .child(gpui::window_button(button.of_window(), buttons.manner, look))
            }
            Corner::Look { form, marks, .. } => {
                let part = button.part();
                let ink = p.surface(part, State::Rest).ink_or(p.text_secondary);
                let beside = form.inset.x + form.close.x + Self::BESIDE_CLOSE;
                div()
                    .id(id)
                    .absolute()
                    .top(px(form.inset.y))
                    .map(|d| match (button, form.place) {
                        (CornerButton::Close, CaptionPlace::AtEnd) => d.right(px(form.inset.x)),
                        (CornerButton::Close, CaptionPlace::CloseFirst | CaptionPlace::AtStart) => {
                            d.left(px(form.inset.x))
                        }
                        (CornerButton::Maximize, CaptionPlace::AtEnd) => d.right(px(beside)),
                        (CornerButton::Maximize, CaptionPlace::CloseFirst) => d.right(px(form.inset.x)),
                        (CornerButton::Maximize, CaptionPlace::AtStart) => d.left(px(beside)),
                    })
                    .w(px(Self::look_width(form, button)))
                    .h(px(form.close.y))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(p.control_radius()))
                    .dress_as(part, State::Rest, p)
                    .children(mark(marks, button.of_window(), maximized).map(|g| glyph(g, form.close.y, ink)))
            }
        }
    }

    /// Width of a look's own `button`: the one that maximizes is as wide as high.
    fn look_width(form: OwnCorner, button: CornerButton) -> f32 {
        match button {
            CornerButton::Close => form.close.x,
            CornerButton::Maximize => form.close.y,
        }
    }

    /// What `buttons` take from the end of a dialog's first line: nothing where they lie in a title bar.
    pub(crate) fn taken(self, buttons: &[CornerButton]) -> f32 {
        match self {
            Corner::Look { title_bar, .. } | Corner::System { title_bar, .. } if title_bar > 0.0 => 0.0,
            Corner::Look { form, .. } => {
                let widths: f32 = buttons.iter().map(|b| Self::look_width(form, *b)).sum();
                widths + Self::BETWEEN_TAKEN * buttons.len().saturating_sub(1) as f32
            }
            // Buttons at the left lie above the first line, not beside its end.
            Corner::System { buttons: system, bar, .. } => match system.in_dialog(&Self::ALL).side {
                WindowButtonSide::Left => 0.0,
                WindowButtonSide::Right => {
                    let row = f32::from(Self::metrics(system, bar).row(buttons.len()));
                    (Self::BORDER + row - f32::from(m::DIALOG_PADDING)).max(0.0) + Self::BETWEEN_TAKEN
                }
            },
        }
    }

    /// What the button that closes takes of the end of a title bar above the dialog.
    pub(crate) fn beside_title(self) -> f32 {
        match self {
            Corner::Look { form, .. } => form.inset.x + form.close.x,
            Corner::System { buttons, bar, .. } => Self::BORDER + f32::from(Self::metrics(buttons, bar).row(1)),
        }
    }
}
