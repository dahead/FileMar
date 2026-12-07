//! Self-update for all windows: a background thread checks the sources 20 s after the start and every 4 hours
//! (or when asked), "Update now" downloads and checks the package on a worker, and the runner swaps the program
//! and restarts with the session ([`crate::app::Request::InstallUpdate`]). Every window shows the state in its
//! status bar and on the settings' updates page; workers wake all windows through the runner.

mod check;
mod download;
mod failure;
mod fetch;
mod inner;
mod state;
mod updater;

pub(crate) use failure::{InstallError, StartFailure, UpdateFailure};
pub(crate) use state::Phase;
pub(crate) use updater::{ReadyUpdate, Updater};
