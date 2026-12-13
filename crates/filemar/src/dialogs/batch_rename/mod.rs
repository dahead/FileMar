//! Batch rename (F2 with several items selected): a list of search-and-replace rules (literal or regex, each with
//! its own switches and part of the name, applied in order), a name pattern with `{name}`, `{n}`, `{date}`,
//! `{today}`, a case change, and a live preview that highlights the changes and marks conflicts; in the preview
//! items can be left out or get a name typed by hand. The preview is
//! computed on the UI thread from names in memory (no I/O); the renames run on a worker and come back as one
//! [`RenameOutcome::Done`] for the undo stack.

mod columns;
mod dialog;
mod hand_name;
mod icons;
mod inputs;
mod layout;
mod plan;
mod presets;
mod view;

pub(crate) use dialog::{BatchRename, RenameOutcome};
pub(crate) use layout::DialogLayout;
