use super::{Clipboard, Icons, Items, Launcher, Network, Places, Previews, Shells, System, TrashBin, Videos, Volumes};
use crate::types::Capabilities;
use filemar_fs::listing::DirReader;
use filemar_fs::path::{NameRules, PathCase};
use std::sync::Arc;

/// Operating-system services used by the app.
pub trait Platform: Send + Sync {
    /// Short name of the platform, e.g. for logs and the about dialog.
    fn name(&self) -> &'static str;
    /// Facts about this system the UI follows (names, dialogs, window frame, path forms).
    fn capabilities(&self) -> Capabilities;
    fn path_case(&self) -> PathCase;
    fn name_rules(&self) -> NameRules;
    /// Fast native folder enumeration with full attributes.
    fn dir_reader(&self) -> Arc<dyn DirReader>;
    /// What copying, moving and deleting need from the file system: file identity, a copy that keeps what the
    /// file system stores with a file, links as links (`filemar_fs::vfs::Files`).
    fn files(&self) -> Arc<dyn filemar_fs::vfs::Files>;
    /// Reads and writes the tags stored in items (`filemar_core::tags`: Linux extended attribute, Windows alternate
    /// data stream). Blocking: call it from a worker.
    fn tags(&self) -> Arc<dyn filemar_core::tags::TagStore>;
    /// The system trash: moving items there, its room on a volume, its items, restoring and purging.
    fn trash_bin(&self) -> &dyn TrashBin;
    /// Icons, type names and thumbnails (worker threads).
    fn icons(&self) -> &dyn Icons;
    /// Opening files and web addresses, starting programs, the terminal.
    fn launcher(&self) -> &dyn Launcher;
    /// The file list on the system clipboard.
    fn clipboard(&self) -> &dyn Clipboard;
    /// Sidebar locations, drives and volumes, shell folders, disk space.
    fn places(&self) -> &dyn Places;
    /// Network drives, server connections and the SSH agent.
    fn network(&self) -> &dyn Network;
    /// Details, permissions and links of single items.
    fn items(&self) -> &dyn Items;
    /// filemar in the system: command line, restart, autostart, default file manager, tray, appearance, updates.
    fn system(&self) -> &dyn System;
    /// Installed shells and their pseudo terminals for the embedded terminal.
    fn shells(&self) -> &dyn Shells;
    /// Decoding videos for the video folder view: facts, stills and playback (worker threads).
    fn videos(&self) -> &dyn Videos;
    /// Mounting and unmounting volumes (Linux UDisks2, macOS `diskutil`); `None` where the user cannot.
    fn volumes(&self) -> Option<&dyn Volumes>;
    /// The system's preview handlers (Windows); `None` where it has none.
    fn previews(&self) -> Option<&dyn Previews>;
}
