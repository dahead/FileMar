//! Wayland clipboard through the data-control protocol (`wl-clipboard-rs`). Fails on compositors without it
//! (the caller then uses X11 through XWayland).

use crate::ClipboardFiles;
use std::io::{self, Read};
use wl_clipboard_rs::{copy, paste};

fn err(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

/// Offers the formats; a background thread (started by `wl-clipboard-rs`) serves paste requests until another
/// application takes over the clipboard.
pub fn set(formats: &[(&'static str, Vec<u8>)]) -> io::Result<()> {
    let sources = formats
        .iter()
        .map(|(mime, data)| copy::MimeSource {
            source: copy::Source::Bytes(data.clone().into_boxed_slice()),
            mime_type: copy::MimeType::Specific((*mime).to_owned()),
        })
        .collect();
    copy::Options::new().copy_multi(sources).map_err(err)
}

pub fn get() -> io::Result<Option<ClipboardFiles>> {
    let (clipboard, seat) = (paste::ClipboardType::Regular, paste::Seat::Unspecified);
    let offered: Vec<String> = match paste::get_mime_types(clipboard, seat) {
        Ok(types) => types.into_iter().collect(),
        Err(paste::Error::ClipboardEmpty | paste::Error::NoSeats) => return Ok(None),
        Err(e) => return Err(err(e)),
    };
    let mut read = |mime: &str| -> Option<Vec<u8>> {
        let (mut pipe, _) = paste::get_contents(clipboard, seat, paste::MimeType::Specific(mime)).ok()?;
        let mut data = Vec::new();
        pipe.read_to_end(&mut data).ok()?;
        Some(data)
    };
    Ok(super::decode(&offered, &mut read))
}
