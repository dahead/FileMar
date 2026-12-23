//! File operations: copy, move, delete and move to trash, each on its own thread with a count of the totals (for
//! copy and move on this computer on a thread of its own while the copy already runs), progress, pause / resume /
//! cancel and conflict decisions. They run as [`Job`]s, like the other operations of the panel (copy to new names,
//! new items, links, archives).
//!
//! Copy, move and delete have one engine on [`Vfs`](crate::vfs::Vfs), for this computer and servers alike: on this
//! computer it works through the platform's [`Files`], between file systems it streams the content. Only this
//! computer has a trash and undo.
//!
//! Rules:
//! - The operation always continues after an error; errors are collected as (path, cause).
//! - Copying into the same folder creates "name - Copy.ext"; moving into the same folder does nothing.
//! - A folder is never copied or moved into itself or a subfolder of itself.
//! - Moving tries a rename first within one file system and falls back to copy + delete across volumes.
//! - Existing folders are merged; existing files are a conflict (replace, skip, keep both).
//! - Links are never followed: delete removes only the link, copy makes a link to the same target.
//! - Pipes, sockets and devices are not copied; each is reported.
//! - A file is never copied onto itself (the same file by another path or a hard link); replacing writes the new
//!   file under a temporary name first, so a cancelled or failed copy leaves the old file as it was.
//! - What the file system keeps with a file travels with it through the platform's [`Files`].

mod cause;
mod conflict;
mod count;
mod engine;
mod links;
mod op;
mod progress;
mod run;
pub(crate) mod scan;
mod sides;
mod totals;
mod trash;

pub use cause::{IoFailure, OpCause};
pub use conflict::{
    Conflict, ConflictHandler, ConflictPlace, ConflictPolicy, ConflictRequest, Decision, FixedDecision, Resolution,
    channel_handler,
};
pub use engine::move_as;
pub use links::{LinkName, NewLink, links_job};
pub use op::{
    Follower, Move, OpContext, OpError, OpKind, OpOutcome, OpRequest, Removal, TransferMode, Trash, into_itself,
};
pub use progress::{Phase, Progress, ProgressSnapshot};
pub use run::run;
pub use totals::Totals;
