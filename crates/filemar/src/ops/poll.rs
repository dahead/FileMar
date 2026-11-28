//! The poll task's timing and its wake-up: while operations run it polls them every [`POLL_INTERVAL`], and sleeps
//! otherwise until something sends on a [`Wake`] (a job ends, a count or a content comparison finishes, an operation
//! starts).

use futures::channel::mpsc::UnboundedSender;
use std::time::Duration;

/// Progress is polled this often while operations run.
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(200);

/// Wakes the poll task.
pub(crate) type Wake = UnboundedSender<()>;
