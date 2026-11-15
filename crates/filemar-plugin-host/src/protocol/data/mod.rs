//! The data the IPC messages carry: contributions, events, queries and their replies, actions and provided data.
//! Each mirrors a struct of `filemar_plugin_api::abi` as owned values.

mod actions;
mod ask;
mod blob;
mod canvas;
mod contrib;
mod events;
mod info;
mod node;
mod provide;
mod query;
mod surface;

pub use actions::*;
pub use ask::*;
pub use blob::Blob;
pub use canvas::*;
pub use contrib::*;
pub use events::*;
pub use info::*;
pub use node::*;
pub use provide::*;
pub use query::*;
pub use surface::*;
