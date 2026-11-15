//! Progress and cancellation while archive data streams: a reader that counts the bytes it hands out and stops once
//! the work is cancelled (and waits while it is paused).

use crate::control::Control;
use crate::file_ops::{Files, Progress};
use std::io::{self, Read};

/// The error a cancelled read returns. Not `ErrorKind::Interrupted`: `io::copy` would retry that forever.
pub fn cancelled() -> io::Error {
    io::Error::other(crate::i18n::t("common.cancelled"))
}

#[derive(Clone, Copy)]
pub(super) struct Meter<'a> {
    pub control: &'a Control,
    pub progress: &'a Progress,
    /// What only the platform can do with a file: links, the executable bit.
    pub files: &'a dyn Files,
}

impl<'a> Meter<'a> {
    pub fn reader<R: Read>(self, inner: R) -> Metered<'a, R> {
        Metered { inner, meter: self }
    }
}

pub(super) struct Metered<'a, R> {
    inner: R,
    meter: Meter<'a>,
}

impl<R: Read> Read for Metered<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.meter.control.checkpoint().map_err(|_| cancelled())?;
        let n = self.inner.read(buf)?;
        self.meter.progress.add_bytes(n as u64);
        Ok(n)
    }
}
