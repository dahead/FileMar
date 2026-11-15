//! A file being stored in a new archive: a read error of the file itself (not a cancel, not a write error of the
//! archive) is kept apart, so the writer can leave that one file out – or, in a tar whose header announced the size
//! already, fill the rest with zeros – and go on with the next one.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, Read};

pub(super) struct Source<'a> {
    file: File,
    /// Bytes still to hand out.
    left: u64,
    /// After an error or an early end: hand out zeros until `left` is used up (a tar entry of a fixed size).
    fill: bool,
    /// The file's own read error, or a note that it ended early.
    failed: &'a Cell<Option<io::Error>>,
}

impl<'a> Source<'a> {
    /// At most `len` bytes of `file`; `fill`: exactly `len` bytes, zeros after an error or an early end.
    pub fn new(file: File, len: u64, fill: bool, failed: &'a Cell<Option<io::Error>>) -> Self {
        Source { file, left: len, fill, failed }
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
            Ok(0) if self.fill => {
                self.failed.set(Some(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    crate::i18n::t("archive.file_got_shorter"),
                )));
                Ok(self.zeros(buf))
            }
            Ok(n) => {
                self.left -= n as u64;
                Ok(n)
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => Err(e),
            Err(e) if self.fill => {
                self.failed.set(Some(e));
                Ok(self.zeros(buf))
            }
            Err(e) => {
                let kind = e.kind();
                self.failed.set(Some(e));
                Err(io::Error::new(kind, crate::i18n::t("archive.read_error")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, Write};

    #[test]
    fn a_short_file_is_filled_to_its_announced_size() {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(b"abc").unwrap();
        f.rewind().unwrap();
        let failed = Cell::new(None);
        let mut out = Vec::new();
        Source::new(f, 5, true, &failed).read_to_end(&mut out).unwrap();
        assert_eq!(out, b"abc\0\0");
        assert!(failed.take().is_some());
    }

    #[test]
    fn a_growing_file_stops_at_its_size() {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(b"abcdef").unwrap();
        f.rewind().unwrap();
        let failed = Cell::new(None);
        let mut out = Vec::new();
        Source::new(f, 4, true, &failed).read_to_end(&mut out).unwrap();
        assert_eq!(out, b"abcd");
        assert!(failed.take().is_none());
    }
}
