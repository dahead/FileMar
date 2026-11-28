//! Progress and cancellation while archive data streams: a reader that counts the bytes it hands out and stops once
//! the work is cancelled (and waits while it is paused).

use crate::control::Control;
use crate::file_ops::Progress;
use crate::vfs::Files;
use std::io::{self, Read};

#[derive(Clone, Copy)]
pub(super) struct Meter<'a> {
    pub control: &'a Control,
    pub progress: &'a Progress,
    /// What only the platform can do with a file: links, the executable bit.
    pub files: &'a dyn Files,
}

impl<'a> Meter<'a> {
    pub(super) fn reader<R: Read>(self, inner: R) -> Metered<'a, R> {
        Metered { inner, meter: self }
    }
}

pub(super) struct Metered<'a, R> {
    inner: R,
    meter: Meter<'a>,
}

impl<R: Read> Read for Metered<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // `Cancelled` in the error, not `ErrorKind::Interrupted`: `io::copy` would retry that forever.
        self.meter.control.checkpoint()?;
        let n = self.inner.read(buf)?;
        self.meter.progress.add_bytes(n as u64);
        Ok(n)
    }
}
