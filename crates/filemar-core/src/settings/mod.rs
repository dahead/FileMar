//! User settings (`settings.toml`). Changing state that is not a preference (open tabs, window positions,
//! recent folders) lives in the session instead, see [`crate::session`].

mod floating;
mod groups;
mod ranges;
mod record;
mod store;

pub use crate::columns::*;
pub use crate::kinds::*;
pub use crate::sort_order::SortOrder;
pub use floating::*;
pub use groups::*;
pub use ranges::*;
pub use record::Settings;
pub use store::{ImportError, LeftOut, NamelessList};
