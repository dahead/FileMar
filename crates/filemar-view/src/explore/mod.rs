//! What the views that walk through a folder share (the first-person view, the platformer): an action's key and the
//! actions held ([`keys`]), the files carried along ([`carried`]), text on plates ([`plate`]), the last message
//! ([`toast`]), the path as breadcrumbs ([`breadcrumbs`]), the folders walked through ([`visited`]), the panels
//! over the world ([`panel`]) and the image the world is drawn into ([`pixel_canvas`]).

pub mod breadcrumbs;
pub mod carried;
pub mod keys;
pub mod panel;
pub mod pixel_canvas;
pub mod plate;
pub mod toast;
pub mod visited;
