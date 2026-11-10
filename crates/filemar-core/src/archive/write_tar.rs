//! Writing the tar family: plain tar, tar.gz (flate2), tar.xz (lzma-rust2's encoder) and tar.zst (ruzstd). The
//! zstd encoder only pulls its input from a reader, so for tar.zst the tar stream is written on a second thread into
//! a pipe that the encoder reads.

use super::compress::{Item, Walk};
use super::format::ArchiveFormat;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};

pub(super) fn write(format: ArchiveFormat, walk: &Walk, file: File, level: u32) -> io::Result<()> {
    let out = BufWriter::with_capacity(256 * 1024, file);
    match format {
        ArchiveFormat::Tar => tar_into(walk, out)?.flush(),
        ArchiveFormat::TarGz => {
            let gz = flate2::write::GzEncoder::new(out, flate2::Compression::new(level));
            tar_into(walk, gz)?.finish()?.flush()
        }
        ArchiveFormat::TarXz => {
            let xz = lzma_rust2::XzWriter::new(out, lzma_rust2::XzOptions::with_preset(level))?;
            tar_into(walk, xz)?.finish()?.flush()
        }
        ArchiveFormat::TarZst => zstd(walk, out, level),
        ArchiveFormat::Zip | ArchiveFormat::SevenZ => Err(io::Error::other("not a tar format")),
    }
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
        Item::File(path, name, meta) => {
            let mut header = tar::Header::new_gnu();
            header.set_metadata(&meta);
            // A file that grows meanwhile must not write more than its header announces.
            let data = walk.meter.reader(File::open(&path)?).take(meta.len());
            tar.append_data(&mut header, name, data)
        }
    })?;
    tar.into_inner()
}

/// tar.zst: level 0 stores, every other level is ruzstd's "fastest" (its only other implemented level).
fn zstd(walk: &Walk, mut out: BufWriter<File>, level: u32) -> io::Result<()> {
    let level = if level == 0 {
        ruzstd::encoding::CompressionLevel::Uncompressed
    } else {
        ruzstd::encoding::CompressionLevel::Fastest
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
        tar.join().unwrap_or_else(|_| Err(io::Error::other("the tar writer crashed")))?;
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
