//! The press that opens a context menu ([`ContextPress`]) with what the menu is about ([`MenuSubject`]): that stays
//! clear while the rest of the window recedes behind the menu.

use filemar_ui_base::geom::Rect;
use gpui::{
    App, Bounds, InteractiveElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Styled as _, Window,
    canvas,
};
use std::cell::Cell;
use std::rc::Rc;

/// What a context menu is about, as it is drawn in the window. Without areas the menu is about the place as a whole
/// (a folder), and nothing stands out.
#[derive(Clone, Debug, Default)]
pub(crate) struct MenuSubject(Vec<Rect>);

impl MenuSubject {
    /// Things drawn in `areas` (window coordinates).
    pub(crate) fn drawn_in(areas: impl IntoIterator<Item = Rect>) -> Self {
        MenuSubject(areas.into_iter().filter(Rect::is_positive).collect())
    }

    pub(crate) fn areas(&self) -> &[Rect] {
        &self.0
    }
}

/// A context menu was asked for.
#[derive(Clone, Debug)]
pub(crate) struct ContextPress {
    /// Where the menu opens (window coordinates).
    pub(crate) at: Point<Pixels>,
    pub(crate) about: MenuSubject,
}

/// An element with a context menu.
pub(crate) trait OnContextPress: InteractiveElement + ParentElement + Sized {
    /// Runs `open` when the right button is pressed on the element, which the menu is then about.
    fn on_context_press(self, open: impl Fn(&ContextPress, &mut Window, &mut App) + 'static) -> Self {
        let drawn = Rc::new(Cell::new(Bounds::default()));
        let seen = drawn.clone();
        let measure =
            canvas(move |bounds, window, _| seen.set(bounds.intersect(&window.content_mask().bounds)), |_, _, _, _| {});
        self.child(measure.absolute().inset_0()).on_mouse_down(
            MouseButton::Right,
            move |e: &MouseDownEvent, window, cx| {
                let about = MenuSubject::drawn_in([Rect::from_bounds(drawn.get())]);
                open(&ContextPress { at: e.position, about }, window, cx);
            },
        )
    }
}

impl<E: InteractiveElement + ParentElement> OnContextPress for E {}
