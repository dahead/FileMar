//! Batch rename (F2 with several items selected): search and replace (literal or regex), a name pattern with
//! `{name}`, `{n}`, `{date}`, `{today}`, case conversion, and a live preview that marks conflicts. The preview is
//! computed on the UI thread from names in memory (no I/O); the renames run on a worker and come back as one
//! [`RenameOutcome::Done`] for the undo stack.

mod dialog;
mod inputs;
mod layout;
mod plan;
mod view;

pub(crate) use dialog::{BatchRename, RenameOutcome};
pub(crate) use layout::DialogLayout;
