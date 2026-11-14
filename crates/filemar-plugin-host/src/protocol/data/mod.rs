//! The data the IPC messages carry: contributions, events, queries and their replies, actions and provided data.
//! Each mirrors a struct of `filemar_plugin_api::abi` as owned values.

mod actions;
mod blob;
mod contrib;
mod events;
mod info;
mod provide;
mod query;
mod vfs;

pub use actions::*;
pub use blob::Blob;
pub use contrib::*;
pub use events::*;
pub use info::*;
pub use provide::*;
pub use query::*;
pub use vfs::*;
