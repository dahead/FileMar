//! The part of a list that the views read and change ([`ListCore`]) and its parts: the items and what an index into
//! them means ([`Content`]), which of them are shown in which order ([`Shown`]), and where they were painted
//! ([`Viewport`]). The items, their order and the selection change only through the core's operations, which keep
//! them in step.

mod content;
mod items;
mod list_core;
mod selecting;
mod shown;
mod viewport;

pub use content::ListingStamp;
pub use content::{BuiltStamp, Content, IndexStamp, ItemRef, NamedRef};
pub use items::Items;
pub use list_core::ListCore;
pub use selecting::Selecting;
pub use shown::Shown;
