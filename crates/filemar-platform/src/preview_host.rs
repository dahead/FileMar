//! The system's file previews (Windows preview handlers: PDF, Office, mail, … as in Explorer's preview pane; macOS:
//! Quick Look) shown in a native child window or view over a part of filemar's window
//! ([`crate::PreviewHost::attach_preview_host`]). The app reserves the area (quick look), tells the host where it is
//! each frame and draws a spinner or a message below it while the host loads or after it failed.

use filemar_fs::path::LocalPath;

/// An area of the window's client area in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// What the host shows. Its byte form lets a thread hand it over in an atomic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum HostState {
    /// Nothing (hidden).
    #[default]
    Hidden = 0,
    /// The preview handler is starting or reading the file.
    Loading = 1,
    /// The preview is on screen.
    Shown = 2,
    /// The file has no preview handler or the handler failed.
    Failed = 3,
}

impl TryFrom<u8> for HostState {
    type Error = u8;

    fn try_from(byte: u8) -> Result<HostState, u8> {
        [HostState::Hidden, HostState::Loading, HostState::Shown, HostState::Failed]
            .into_iter()
            .find(|state| *state as u8 == byte)
            .ok_or(byte)
    }
}

/// The native preview of one window. Dropping it removes the preview.
pub trait NativePreview {
    /// Shows `path` in `rect` (loading it when it is another file than the last one) and keeps it there.
    fn show(&mut self, path: &LocalPath, rect: PixelRect);
    /// Removes the preview (unloads the handler).
    fn hide(&mut self);
    fn state(&self) -> HostState;
}
