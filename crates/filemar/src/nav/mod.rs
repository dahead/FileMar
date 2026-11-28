//! The navigation bar below the tabs: back, forward and up buttons (a right click or holding back / forward lists the
//! history), the address bar and refresh. The address bar shows the folder as breadcrumbs ([`crumbs`]) with a
//! subfolder picker behind every chevron ([`picker`]); a click on its free space (or Ctrl+L) turns it into a text
//! field that completes folder names ([`complete`]). The drop-down at its right end lists recent folders. The window
//! draws it (`app/nav_bar.rs`); this module holds its state and logic.

mod bar;
pub(crate) mod complete;
pub(crate) mod crumbs;
pub(crate) mod picker;
pub(crate) mod typed;

pub(crate) use bar::{Edit, NavAction, NavBar, Note, address_text, tooltip};
pub(crate) use typed::expand;
