//! maynard: an element drawn off the place it was laid out, for controls that rise under the pointer.

use crate::{App, GlobalElementId, Pixels, Point, StyleRefinement, Window};

/// What the pointer is doing with an element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerContact {
    /// The pointer is elsewhere.
    #[default]
    Away,
    /// The pointer is over the element.
    Over,
    /// A mouse button pressed on the element is still down.
    Pressed,
}

/// How an element is drawn in one frame: moved by `offset` with everything in it, and with `style` on top of its
/// base style. The area where the element itself answers the pointer stays where it was laid out, so the element
/// does not slip away from under the pointer; the elements inside answer where they are drawn. The style is for
/// what is painted: the layout is done by then.
#[derive(Clone, Debug, Default)]
pub struct ElementPose {
    /// How far the element is moved.
    pub offset: Point<Pixels>,
    /// What is drawn differently.
    pub style: StyleRefinement,
}

/// Decides the pose of an element once per frame, before its children are placed. The id is `None` for an element
/// without one, which then always counts as [`PointerContact::Away`].
pub(crate) type Poser =
    Box<dyn FnOnce(PointerContact, Option<&GlobalElementId>, &mut Window, &mut App) -> ElementPose>;
