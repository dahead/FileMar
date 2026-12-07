//! Writing the tar family: plain tar, tar.gz (flate2), tar.xz (lzma-rust2's encoder) and tar.zst (ruzstd). The
//! zstd encoder only pulls its input from a reader, so for tar.zst the tar stream is written on a second thread into
//! a pipe that the encoder reads.

use super::compress::CompressionLevel;
use super::source::{Shortfall, Source};
use super::walk::{Item, Walk};
use crate::path::TarCompression;
use crate::transfer::OpCause;
use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};

/// `input`: about how many bytes the tar stream has (the files' sizes plus the tar overhead).
pub(super) fn write(
    compression: TarCompression,
    walk: &Walk,
    file: File,
    level: CompressionLevel,
    input: u64,
) -> io::Result<()> {
    let out = BufWriter::with_capacity(256 * 1024, file);
    match compression {
        TarCompression::Plain => tar_into(walk, out)?.flush(),
        TarCompression::Gz => {
            let gz = flate2::write::GzEncoder::new(out, flate2::Compression::new(level.number()));
            tar_into(walk, gz)?.finish()?.flush()
        }
        TarCompression::Xz => {
            let xz = lzma_rust2::XzWriter::new(out, xz_options(level.number(), input))?;
            tar_into(walk, xz)?.finish()?.flush()
        }
        TarCompression::Zst => zstd(walk, out, level),
    }
}

/// The xz options of `level`, with the dictionary no larger than the input (as the `xz` tool does): the encoder's
/// match finder takes several times the dictionary's size (64 MiB at the default level), which a small archive
/// does not need; a dictionary larger than the input compresses no better.
pub(super) fn xz_options(level: u32, input: u64) -> lzma_rust2::XzOptions {
    let mut options = lzma_rust2::XzOptions::with_preset(level);
    let needed = input.max(u64::from(lzma_rust2::DICT_SIZE_MIN)).next_power_of_two();
    let dict = &mut options.lzma_options.dict_size;
    *dict = (*dict).min(u32::try_from(needed).unwrap_or(u32::MAX));
    options
}

/// Writes every item as a tar stream into `out` and returns it after the end-of-archive blocks.
fn tar_into<W: Write>(walk: &Walk, out: W) -> io::Result<W> {
    let mut tar = tar::Builder::new(out);
    tar.follow_symlinks(false);
    walk.each(|item| match item {
        Item::Dir(name, meta) => {
            let mut header = tar::Header::new_gnu();
            header.set_metadata(&meta);
            header.set_size(0);
            tar.append_data(&mut header, format!("{name}/"), io::empty())
        }
        Item::File(file, path, name, meta) => {
            let mut header = tar::Header::new_gnu();
            header.set_metadata(&meta);
            // Exactly the size the header announces: a file that grows meanwhile is cut, one that shrinks or fails
            // to read is filled with zeros (and reported), so the archive stays readable.
            let failed = Cell::new(None);
            let data = walk.meter().reader(Source::new(file, meta.len(), Shortfall::PadWithZeros, &failed));
            tar.append_data(&mut header, name.as_str(), data)?;
            if let Some(e) = failed.take() {
                walk.skip(&path, OpCause::StoredIncomplete(e.into()));
            }
            Ok(())
        }
        // As a link, with its target text as it is: nothing outside the selection gets into the archive.
        Item::Link(path, name, meta) => match std::fs::read_link(&path) {
            Ok(target) => {
                let mut header = tar::Header::new_gnu();
                header.set_metadata(&meta);
                header.set_size(0);
                tar.append_link(&mut header, name.as_str(), target)
            }
            Err(e) => {
                walk.skip(&path, e);
                Ok(())
            }
        },
    })?;
    tar.into_inner()
}

/// tar.zst: "store" stores, every other level is ruzstd's "fastest" (its only other implemented level).
fn zstd(walk: &Walk, mut out: BufWriter<File>, level: CompressionLevel) -> io::Result<()> {
    let level = match level {
        CompressionLevel::Store => ruzstd::encoding::CompressionLevel::Uncompressed,
        CompressionLevel::Level(_) => ruzstd::encoding::CompressionLevel::Fastest,
    };
    let (reader, writer) = io::pipe()?;
    std::thread::scope(|scope| {
        let tar = std::thread::Builder::new()
            .name("filemar tar".into())
            .spawn_scoped(scope, move || tar_into(walk, writer).map(drop))?;
        // The encoder unwraps every read and write error: these wrappers hand it an end of input or a working sink
        // instead and keep the error.
        let mut source = Quiet { inner: reader, error: None };
        let mut drain = Quiet { inner: &mut out, error: None };
        ruzstd::encoding::compress(&mut source, &mut drain, level);
        let Quiet { inner: reader, error: read_error } = source;
        // Closing the pipe ends a tar writer that is still writing (the encoder stopped early).
        drop(reader);
        tar.join().unwrap_or_else(|_| Err(io::Error::other(filemar_i18n::t("archive.writer_crashed"))))?;
        match read_error.or(drain.error) {
            Some(e) => Err(e),
            None => Ok(()),
        }
    })?;
    out.flush()
}

struct Quiet<T> {
    inner: T,
    error: Option<io::Error>,
}

impl<T: Read> Read for Quiet<T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.error.is_some() {
            return Ok(0);
        }
        loop {
            match self.inner.read(buf) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    self.error = Some(e);
                    return Ok(0);
                }
                Ok(n) => return Ok(n),
            }
        }
    }
}

impl<T: Write> Write for Quiet<T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.error.is_none()
            && let Err(e) = self.inner.write_all(buf)
        {
            self.error = Some(e);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.error.is_none()
            && let Err(e) = self.inner.flush()
        {
            self.error = Some(e);
        }
        Ok(())
    }
}
