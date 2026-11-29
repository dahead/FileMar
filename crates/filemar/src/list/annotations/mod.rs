//! What the list knows about its items beside the listing, each part owning the stamp its data was made for and
//! answering itself whether it is outdated: the facts read per item on workers ([`ItemFacts`]: calculated folder
//! sizes, media dimensions and durations). [`Annotations`] holds the parts and routes the changes that concern them (a
//! read replaced the items, the memory budget dropped them); the list's operations that need other parts as well
//! (the shown folders, the painted rows, the item paths, a new sort) are in `folder_sizes.rs` and `media.rs`.

mod facts;
mod folder_sizes;
mod media;
mod state;

pub(in crate::list) use folder_sizes::FolderSize;
pub(in crate::list) use state::Annotations;
