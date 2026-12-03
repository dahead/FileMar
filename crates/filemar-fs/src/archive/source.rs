//! A file being stored in a new archive: a read error of the file itself (not a cancel, not a write error of the
//! archive) is kept apart, so the writer can leave that one file out – or, in a tar whose header announced the size
//! already, fill the rest with zeros – and go on with the next one.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, Read};

/// What a [`Source`] does when its file fails or ends before the length it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shortfall {
    /// It ends there (a read error goes to the writer).
    Stop,
    /// It hands out zeros up to the length (a tar entry whose header announced the size).
    PadWithZeros,
}

pub(super) struct Source<'a> {
    file: File,
    /// Bytes still to hand out.
    left: u64,
    shortfall: Shortfall,
    /// The file's own read error, or a note that it ended early.
    failed: &'a Cell<Option<io::Error>>,
}

impl<'a> Source<'a> {
    /// At most `len` bytes of `file`; exactly `len` with [`Shortfall::PadWithZeros`].
    pub(super) fn new(file: File, len: u64, shortfall: Shortfall, failed: &'a Cell<Option<io::Error>>) -> Self {
        Source { file, left: len, shortfall, failed }
    }

    fn zeros(&mut self, buf: &mut [u8]) -> usize {
        let n = buf.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        buf[..n].fill(0);
        self.left -= n as u64;
        n
    }

    fn failed_already(&self) -> bool {
        let error = self.failed.take();
        let failed = error.is_some();
        self.failed.set(error);
        failed
    }
}

impl Read for Source<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 || buf.is_empty() {
            return Ok(0);
        }
        if self.failed_already() {
            return Ok(self.zeros(buf));
        }
        let max = buf.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        match self.file.read(&mut buf[..max]) {
            Ok(0) if self.shortfall == Shortfall::PadWithZeros => {
                self.failed.set(Some(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    filemar_i18n::t("archive.file_got_shorter"),
                )));
                Ok(self.zeros(buf))
            }
            Ok(n) => {
                self.left -= n as u64;
                Ok(n)
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => Err(e),
            Err(e) if self.shortfall == Shortfall::PadWithZeros => {
                self.failed.set(Some(e));
                Ok(self.zeros(buf))
            }
            Err(e) => {
                let kind = e.kind();
                self.failed.set(Some(e));
                Err(io::Error::new(kind, filemar_i18n::t("archive.read_error")))
            }
        }
    }
}
