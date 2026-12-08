use crate::types::{ClipboardFiles, ClipboardIntent};
use std::io;
use std::path::PathBuf;

/// The system clipboard's file list ([`crate::Platform::clipboard`]).
pub trait Clipboard: Send + Sync {
    /// Puts a file list on the clipboard, for copying or (cut) moving when it is pasted.
    fn set_clipboard_files(&self, paths: &[PathBuf], intent: ClipboardIntent) -> io::Result<()>;
    /// The file list on the clipboard, if there is one.
    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>>;
}
