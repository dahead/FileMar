//! A view drawn into the viewport's body as a whole (no grid): where it starts, and drops that go to the shown folder.

use crate::view_cx::{ViewMut, ViewRead};
use crate::view_roles::DragOver;
use filemar_ui_base::geom::V2;

/// [`ListView::origin`](crate::view_roles::ListView::origin) of such a view: the body's top left corner.
pub fn body_origin(vcx: &ViewRead<'_>) -> (f32, f32) {
    let body = vcx.core.viewport().body();
    (body.left(), body.top())
}

/// [`ListView::drag_over`](crate::view_roles::ListView::drag_over) of a view without its own drop targets: a drop
/// inside the body goes to the shown folder.
pub fn drop_into_shown(vcx: &ViewMut<'_>, p: V2) -> DragOver {
    let target = vcx.core.place().filter(|_| vcx.core.viewport().body().contains(p)).cloned();
    DragOver { target, changed: false }
}
