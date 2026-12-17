//! Popups for GPUI: menus, drop-downs and suggestion lists that lie over the window's content. A [`popup`] is a
//! child of the element that opens it; while the frame is prepared it reads that element's bounds and places its
//! content by a [`Placement`]: at a window position (a context menu, only pushed into the window), or beside the
//! element ([`Beside`]: on the wanted [`Side`] when it has room, else on the opposite one, else on the one with more
//! room, lined up by [`Align`]). Popups stay inside the [`PopupArea`], [`EDGE_MARGIN`] away from the window's edges
//! and off the frame a window with client decorations draws itself.
//!
//! What lies over what is an explicit [`Layer`]: a popup opened from something lies on that thing's layer's
//! [`Layer::popup`], a dialog on [`Layer::dialog`] over every popup under it.
//!
//! Parts: `placement` (where a popup goes), `area` (the room it has), `layer` (the draw order) and `element` (the
//! element that measures, places and defers).

mod area;
mod element;
mod layer;
mod placement;

pub use area::{EDGE_MARGIN, PopupArea};
pub use element::{Popup, popup};
pub use layer::Layer;
pub use placement::{Align, Beside, Placement, Side};
