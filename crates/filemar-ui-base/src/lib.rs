//! filemar's UI base: what the app, its widgets and every view build on, with no knowledge of lists, tabs or
//! windows. Animation ([`anim`]), screen directions ([`axis`]), color values and conversions ([`color`]), the theme core ([`theme`]: palettes, metrics, the
//! system theme), key presses ([`keys`]), formatting ([`format`]), the names of places on screen ([`place_label`]), worker threads ([`worker`]), logging ([`trace`]),
//! notices to the user ([`notice`]), line drawing for icons painted in code ([`pen`]), 2D geometry ([`geom`]) and text painting ([`text`]),
//! scroll bars with a channel ([`scroll_bar`]), pages that take each other's place ([`page_turn`]).

pub mod anim;
pub mod axis;
pub mod color;
pub mod format;
pub mod geom;
pub mod keys;
pub mod notice;
pub mod page_turn;
pub mod pen;
pub mod place_label;
pub mod scroll_bar;
pub mod text;
pub mod theme;
pub mod trace;
pub mod worker;
