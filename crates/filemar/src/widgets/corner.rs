//! The buttons in the upper corner of a dialog ([`Corner`]): the one that closes it and, for dialogs the user can
//! make larger, the one that maximizes it ([`CornerButton`]). The corner places and draws them; what a click does
//! and what the tooltip says is the caller's. [`mark`] is the symbol a look's own button shows, in a dialog as in the
//! window's title bar.

use crate::glyphs::{Glyph, glyph};
use filemar_ui_base::theme::Palette;
use filemar_ui_base::theme::look::{CaptionMarks, CaptionPlace, DialogCorner, DressControl as _, Part, State};
use gpui::{
    Div, ElementId, InteractiveElement as _, ParentElement as _, Stateful, Styled as _, WindowButton, div,
    prelude::FluentBuilder as _, px,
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
    /// The look's own.
    Look { form: DialogCorner, marks: CaptionMarks },
}

impl Corner {
    /// Space between the button that closes a dialog and the one beside it.
    const BESIDE_CLOSE: f32 = 4.0;
    /// Space the first line of a dialog keeps between two buttons it leaves room for.
    const BETWEEN_TAKEN: f32 = 8.0;

    pub(crate) fn of(p: &Palette) -> Self {
        let sizes = p.look.sizes();
        Corner::Look { form: sizes.dialog, marks: sizes.caption.marks }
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
            Corner::Look { form, marks } => {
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
    fn look_width(form: DialogCorner, button: CornerButton) -> f32 {
        match button {
            CornerButton::Close => form.close.x,
            CornerButton::Maximize => form.close.y,
        }
    }

    /// What `buttons` take from the end of a dialog's first line: nothing where they lie in a title bar.
    pub(crate) fn taken(self, buttons: &[CornerButton]) -> f32 {
        match self {
            Corner::Look { form, .. } if form.title_bar > 0.0 => 0.0,
            Corner::Look { form, .. } => {
                let widths: f32 = buttons.iter().map(|b| Self::look_width(form, *b)).sum();
                widths + Self::BETWEEN_TAKEN * buttons.len().saturating_sub(1) as f32
            }
        }
    }
}
