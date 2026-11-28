//! The shelf as a window shows it (flyout and pinned panel): the view ([`ShelfView`]), its footer and the bookkeeping
//! of rows arriving and leaving. The shelf itself is the process's (`crate::shelf`); the window the view is in comes
//! in as a [`ShelfWindow`].

mod footer;
mod motion;
mod view;
mod window;

pub(crate) use view::ShelfView;
pub(crate) use window::{Mode, ShelfWindow};
