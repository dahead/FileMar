use crate::types::ClipboardFiles;
use std::io;
use std::path::PathBuf;

/// The system clipboard's file list ([`crate::Platform::clipboard`]).
pub trait Clipboard: Send + Sync {
    /// Puts a file list on the clipboard; `cut` marks it for moving (paste then moves the files).
    fn set_clipboard_files(&self, paths: &[PathBuf], cut: bool) -> io::Result<()>;
    /// The file list on the clipboard, if there is one.
    fn clipboard_files(&self) -> io::Result<Option<ClipboardFiles>>;
}
