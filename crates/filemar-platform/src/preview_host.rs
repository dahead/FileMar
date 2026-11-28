//! The system's file previews (Windows preview handlers: PDF, Office, mail, … as in Explorer's preview pane) shown
//! in a native child window over a part of filemar's window ([`crate::PreviewHost::attach_preview_host`]). The app
//! reserves the area (quick look), tells the host where it is each frame and draws a spinner or a message below it
//! while the host loads or after it failed.

use filemar_core::place::LocalPath;

/// An area of the window's client area in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// What the host shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostState {
    /// Nothing (hidden).
    #[default]
    Hidden,
    /// The preview handler is starting or reading the file.
    Loading,
    /// The preview is on screen.
    Shown,
    /// The file has no preview handler or the handler failed.
    Failed,
}

/// The native preview of one window. Dropping it removes the preview.
pub trait NativePreview {
    /// Shows `path` in `rect` (loading it when it is another file than the last one) and keeps it there.
    fn show(&mut self, path: &LocalPath, rect: PixelRect);
    /// Removes the preview (unloads the handler).
    fn hide(&mut self);
    fn state(&self) -> HostState;
}
