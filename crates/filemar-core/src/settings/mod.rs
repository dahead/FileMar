//! User settings (`settings.toml`). Changing state that is not a preference (open tabs, window positions,
//! recent folders) lives in the session instead, see [`crate::session`].

mod groups;
mod record;
mod store;

pub use crate::kinds::*;
pub use groups::*;
pub use record::Settings;
pub use store::ImportError;
