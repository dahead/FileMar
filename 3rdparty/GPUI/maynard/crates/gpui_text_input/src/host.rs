//! What a field needs from the application around it ([`FieldHost`]): the colors it paints with, the texts of its
//! context menu, the scroll bar of a field of several lines, and moving a field that got the focus by keyboard into
//! view. The application sets its host once ([`set_field_host`]); without one a field paints in plain colors, its
//! context menu speaks English and it has no scroll bar. The menu itself looks as the application's
//! `gpui_popup_menu::MenuHost` says.

use super::menu::FieldTexts;
use gpui::{AnyElement, App, Bounds, Global, Hsla, Pixels, ScrollHandle, Window, hsla};
use std::rc::Rc;

/// The colors a field paints with; the text itself takes the color of the text style around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldColors {
    /// The placeholder of an empty field.
    pub placeholder: Hsla,
    pub caret: Hsla,
    /// Behind the selected text.
    pub selection: Hsla,
}

impl Default for FieldColors {
    fn default() -> Self {
        Self {
            placeholder: hsla(0., 0., 0.5, 1.),
            caret: hsla(0., 0., 0.9, 1.),
            selection: hsla(0.58, 0.6, 0.5, 0.35),
        }
    }
}

/// What the application gives its fields.
pub trait FieldHost: 'static {
    /// The colors in `window` now.
    fn colors(&self, window: &Window, cx: &App) -> FieldColors;

    /// The texts of the context menu.
    fn texts(&self) -> FieldTexts;

    /// The overlay scroll bar of a field of several lines scrolled by `scroll`, when the lines need one.
    fn scrollbar(&self, scroll: &ScrollHandle, window: &Window, cx: &App) -> Option<AnyElement>;

    /// A field that got the focus by keyboard lies at `target`: a scroll area around it moves it into view.
    fn reveal(&self, target: Bounds<Pixels>, window: &Window);
}

struct HostGlobal(Rc<dyn FieldHost>);

impl Global for HostGlobal {}

/// Makes `host` the host of every field.
pub fn set_field_host(host: impl FieldHost, cx: &mut App) {
    cx.set_global(HostGlobal(Rc::new(host)));
}

/// The fields' host, once the application set one.
pub(super) fn host(cx: &App) -> Option<Rc<dyn FieldHost>> {
    cx.try_global::<HostGlobal>().map(|h| h.0.clone())
}
