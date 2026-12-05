//! Copy, move and delete on [`Vfs`](crate::vfs::Vfs), with the rules of [`file_ops`](super) between any two file
//! systems (this computer, servers). Each top-level source goes into the target on a [`Route`](route::Route): when
//! both are this computer, the calls are the platform's `Files` ones (its copy, links, folder metadata, unlock, file
//! identity); across file systems the content is streamed. A rename is tried first only within one file system; the
//! same file and a folder into itself through links are found by identity only on this computer, elsewhere by the
//! paths. One item and its conflicts is [`transfer`], copying it [`copier`].

mod ask;
mod copier;
mod cx;
mod delete;
mod paths;
mod planner;
mod remove;
mod route;
mod start;
mod transfer;

pub(crate) use delete::delete;
pub use start::move_as;
pub(crate) use start::run;
