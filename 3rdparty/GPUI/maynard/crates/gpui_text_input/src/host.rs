//! What a field needs from the application around it ([`FieldHost`]): the colors it paints with, the texts of its
//! context menu and the menu itself in the application's look, the scroll bar of a field of several lines, and
//! moving a field that got the focus by keyboard into view. The application sets its host once
//! ([`set_field_host`]); without one a field paints in plain colors, has no context menu and no scroll bar.

use super::menu::{FieldTexts, MenuItem};
use gpui::{
    AnyElement, AnyView, App, Bounds, FocusHandle, Global, Hsla, Pixels, ScrollHandle, Window, hsla,
};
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

/// Runs once when the field's context menu closes.
pub type MenuClosed = Box<dyn FnOnce(&mut Window, &mut App)>;

/// The context menu the host opened for a field.
pub struct OpenMenu {
    /// What the field draws at the click (anchored, deferred).
    pub view: AnyView,
    /// The menu's focus: while it has the keyboard the field is not left.
    pub focus: FocusHandle,
    /// The draw order of the deferred menu: above whatever the field may lie in.
    pub priority: usize,
}

/// What the application gives its fields.
pub trait FieldHost: 'static {
    /// The colors in `window` now.
    fn colors(&self, window: &Window, cx: &App) -> FieldColors;

    /// The texts of the context menu.
    fn texts(&self) -> FieldTexts;

    /// Opens the context menu with `items` and gives it the keyboard; `closed` runs once when it closes.
    fn open_menu(
        &self,
        items: Vec<MenuItem>,
        closed: MenuClosed,
        window: &mut Window,
        cx: &mut App,
    ) -> OpenMenu;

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
