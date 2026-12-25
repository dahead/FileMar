use crate::preview_host;
use crate::window::{NativeWindow, Repaint};
use filemar_fs::path::LocalPath;

/// The system's preview handlers, as far as worker threads ask about them ([`crate::Platform::previews`]; Windows:
/// PDF, Office, mail as in Explorer's preview pane; macOS: what Quick Look shows).
pub trait Previews: Send + Sync {
    /// The system has a preview handler for `path` (Windows: a registered `IPreviewHandler`; macOS: a type
    /// Quick Look names). Reads the registry or runs a program: call it from a worker.
    fn has_preview_handler(&self, path: &LocalPath) -> bool;
}

/// The window that shows the system's preview handlers ([`crate::WindowChrome::preview_host`]).
pub trait PreviewHost {
    /// A native preview for `window` (on the UI thread, after the window was created); `repaint` is called when its
    /// state changes. `None` when it cannot be made.
    fn attach_preview_host(
        &self,
        window: NativeWindow,
        repaint: Repaint,
    ) -> Option<Box<dyn preview_host::NativePreview>>;
}
