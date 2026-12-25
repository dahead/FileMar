//! Icon, thumbnail and type name cache, one per process (a GPUI global shared by all windows). Lookups never block:
//! a missing entry is requested from the worker threads ([`worker`]) and shows up a little later – the lists that
//! missed something are notified when results arrive. Keys are 64-bit hashes, so a lookup for a visible row
//! allocates nothing. Images are GPUI [`RenderImage`]s made on the workers; GPUI uploads each to the window's
//! sprite atlas once and keeps it there until it is evicted here.
//!
//! Type icons and type names stay for the whole session. Item icons and thumbnails are keyed by folder and name: they
//! stay when another folder or tab is shown, so switching back shows them at once; only the waiting requests of the
//! left folder are dropped ([`Icons::new_folder`]). The least recently used ones go beyond a pixel budget per kind
//! ([`images`]). [`Icons`] routes to the images ([`images`]) and the worker pool ([`pool`]).
//!
//! With "Create thumbnails ahead" on, the thumbnails of all files of a shown folder are made behind the ones in
//! view ([`Icons::thumbnails_ahead`]); they go into the system's thumbnail cache only, not into this one. How far
//! a folder's are is [`Icons::ahead_progress`].

mod ahead;
mod bars;
mod cache;
mod evicted;
mod images;
mod key;
pub(crate) mod place_glyph;
mod pool;
mod worker;

pub(crate) use ahead::{AheadFile, ShownFiles};
pub(crate) use bars::{BarIcon, bar_icon, begin_frame};
pub(crate) use cache::Icons;
pub(crate) use filemar_view::icon::{ItemAt, LocalItem};
pub(crate) use images::Icon;
pub(crate) use worker::AheadProgress;
