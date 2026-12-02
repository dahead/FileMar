//! The part of a list that the views read and change ([`ListCore`]) and its parts: the items and what an index into
//! them means ([`Content`]), which of them are shown in which order ([`Shown`]), and where they were painted
//! ([`Viewport`]).

mod content;
mod list_core;
mod shown;
mod viewport;

pub use content::ListingStamp;
pub use content::{BuiltStamp, Content, IndexStamp, ItemRef, NamedRef};
pub use list_core::ListCore;
pub use shown::Shown;
