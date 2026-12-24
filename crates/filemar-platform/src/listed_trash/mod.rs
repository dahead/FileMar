//! Trashes the `trash` crate can list, restore from and purge: Windows' Recycle Bin and the freedesktop trash of Linux.
//! Their adapters share it; macOS keeps its trash in a way the crate cannot read.

mod delete;
pub(crate) mod folder;
pub(crate) mod undo;
