//! The navigation pane on the left: the favorites and the platform's locations (user folders, cloud folders,
//! drives, network), grouped under headers that collapse with a
//! click; the user orders the sections and hides the unwanted ones (settings, header menu). The shown folder is
//! highlighted; click opens, middle click opens in a new tab, the context menu has the rest; folders expand into a
//! tree of their subfolders. Its width is
//! resizable and saved with the window's session. The rows are built once per change (settings, locations), the
//! window draws them.

mod cloud;
mod pane;
mod row;
mod servers;
mod tree;

pub(crate) use pane::Sidebar;
pub(crate) use row::{CloudAccount, Entry, NetLink, PairState, Row, RowKind, RowNetwork, SideAction, Sources};

/// A section of the pane (order and visibility are settings).
pub(crate) use filemar_core::navigation::SidebarSection as Section;
