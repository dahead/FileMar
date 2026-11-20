//! Wayland clipboard through the data-control protocol (`wl-clipboard-rs`). Fails on compositors without it
//! (the caller then uses X11 through XWayland).

use crate::ClipboardFiles;
use std::io::{self, Read};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};
use wl_clipboard_rs::{copy, paste};

/// The clipboard owner writes the data into a pipe: one that stops writing (hung) must not block the paste worker
/// for good. Same limit as on X11.
const PASTE_TIMEOUT: Duration = Duration::from_millis(1500);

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
        read_until(&mut pipe, Instant::now() + PASTE_TIMEOUT).ok()
    };
    Ok(super::decode(&offered, &mut read))
}

/// Reads `pipe` to its end, waiting for data only until `deadline` (then `TimedOut`).
fn read_until(pipe: &mut (impl Read + AsFd), deadline: Instant) -> io::Result<Vec<u8>> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let (mut data, mut buf) = (Vec::new(), [0u8; 1 << 14]);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let timeout = Timespec::try_from(left).map_err(err)?;
        match poll(&mut [PollFd::new(&pipe.as_fd(), PollFlags::IN)], Some(&timeout)) {
            Ok(0) => return Err(io::ErrorKind::TimedOut.into()),
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
        }
        // Readable (data or the writer's end): this read does not block.
        match pipe.read(&mut buf) {
            Ok(0) => return Ok(data),
            Ok(n) => data.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn read_until_reads_to_the_end() {
        let (mut reader, mut writer) = std::io::pipe().expect("pipe");
        writer.write_all(b"file:///tmp/a\r\n").expect("write");
        drop(writer);
        let data = read_until(&mut reader, Instant::now() + PASTE_TIMEOUT).expect("read");
        assert_eq!(data, b"file:///tmp/a\r\n");
    }

    #[test]
    fn read_until_gives_up_on_a_writer_that_stops() {
        let (mut reader, mut writer) = std::io::pipe().expect("pipe");
        writer.write_all(b"part").expect("write");
        let error = read_until(&mut reader, Instant::now() + Duration::from_millis(50)).expect_err("timed out");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
}
