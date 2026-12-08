//! File lists on the clipboard in the formats GNOME, KDE and other file managers use (`formats`). Wayland via the
//! data-control protocol when the compositor offers it, otherwise X11 (also through XWayland).

mod formats;
mod wayland;
mod x11;

use crate::types::{ClipboardFiles, ClipboardIntent};
use std::io;
use std::path::PathBuf;

fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

pub(crate) fn set_files(paths: &[PathBuf], intent: ClipboardIntent) -> io::Result<()> {
    let formats = formats::encode(paths, intent);
    if on_wayland() && wayland::set(&formats).is_ok() {
        return Ok(());
    }
    x11::set(formats)
}

pub(super) fn files() -> io::Result<Option<ClipboardFiles>> {
    if on_wayland()
        && let Ok(result) = wayland::get()
    {
        return Ok(result);
    }
    x11::get()
}
