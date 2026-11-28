//! The shelf as a window shows it (flyout and pinned panel): the view ([`ShelfView`]), its footer and the bookkeeping
//! of rows arriving and leaving. The shelf itself is the process's (`crate::shelf`); the window the view is in comes
//! in as a [`ShelfWindow`].
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

mod footer;
mod motion;
mod view;

pub(crate) use view::{Mode, ShelfView, ShelfWindow};
