//! What a drag is over in a view (`S`), and the press waiting for its release (`P`); [`track`] follows a drag for a
//! view that marks its target itself.

use crate::view_cx::ViewMut;
use crate::view_roles::DragOver;
use filemar_fs::path::{ItemPath, PathCase, Place};
use filemar_ui_base::geom::V2;

pub struct DropState<S, P> {
    drop: Option<S>,
    press: Option<P>,
}

impl<S, P> Default for DropState<S, P> {
    fn default() -> Self {
        Self { drop: None, press: None }
    }
}

impl<S: Copy + PartialEq, P> DropState<S, P> {
    pub fn drop(&self) -> Option<S> {
        self.drop
    }

    pub fn is_drop(&self, spot: S) -> bool {
        self.drop == Some(spot)
    }

    pub fn set_drop(&mut self, drop: Option<S>) {
        self.drop = drop;
    }

    /// Ends the drag's target; returns whether there was one.
    pub fn take_drop(&mut self) -> bool {
        self.drop.take().is_some()
    }

    pub fn pressing(&self) -> bool {
        self.press.is_some()
    }

    pub fn press(&self) -> Option<&P> {
        self.press.as_ref()
    }

    pub fn press_mut(&mut self) -> Option<&mut P> {
        self.press.as_mut()
    }

    pub fn set_press(&mut self, press: Option<P>) {
        self.press = press;
    }

    pub fn take_press(&mut self) -> Option<P> {
        self.press.take()
    }
}

/// A view that marks a drag's target itself (its [`DropState`]), for [`track`].
pub trait DropView {
    /// The marked target as a value to compare (the drop highlight changed when it changes).
    type Key: PartialEq;

    fn drop_key(&self) -> Option<Self::Key>;

    /// Forgets the marked target; returns whether there was one.
    fn forget_drop(&mut self) -> bool;

    /// Marks the target of a drop at window point `p` and returns its folder; `None` refuses the drop.
    fn drop_target(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath]) -> Option<Place>;
}

/// Whether a drop into `target` would put a dragged folder into itself or into a folder below it, with paths
/// compared as this system does (`case`, the view host's `path_case`).
pub fn into_itself(target: &Place, dragged: &[ItemPath], case: PathCase) -> bool {
    target.item_path().is_some_and(|target| dragged.iter().any(|d| target.is_under(d, case)))
}

/// [`ListView::drag_over`](crate::view_roles::ListView::drag_over) of a view that marks its target inside its body:
/// the last target is forgotten, a new one marked while `p` is in the body.
pub fn track<V: DropView>(view: &mut V, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath]) -> DragOver {
    let before = view.drop_key();
    view.forget_drop();
    let target = if vcx.core.viewport().body().contains(p) { view.drop_target(vcx, p, dragged) } else { None };
    DragOver { target, changed: view.drop_key() != before }
}
