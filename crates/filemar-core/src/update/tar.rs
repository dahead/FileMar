//! Just enough of tar to take one regular file out of a `.tar.gz` update package: ustar names with prefix, GNU
//! long names, octal and base-256 sizes. Everything else is skipped.

use std::fmt;
use std::io::{self, Read, Write};

const BLOCK: usize = 512;

/// Why a package could not be read.
#[derive(Debug)]
pub enum TarError {
    Io(io::Error),
    /// The archive ends inside an entry.
    CutOff,
    /// A header field holds no size.
    BadHeader,
}

impl From<io::Error> for TarError {
    fn from(e: io::Error) -> Self {
        TarError::Io(e)
    }
}

impl fmt::Display for TarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TarError::Io(e) => e.fmt(f),
            TarError::CutOff => f.write_str(filemar_i18n::t("update.package_cut_off")),
            TarError::BadHeader => f.write_str(filemar_i18n::t("update.package_damaged")),
        }
    }
}

impl std::error::Error for TarError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TarError::Io(e) => Some(e),
            TarError::CutOff | TarError::BadHeader => None,
        }
    }
}

/// Copies the regular file `wanted` (path inside the archive, `./` ignored) from `archive` to `out`.
/// Returns false when the archive has no such file.
pub(crate) fn extract_one(archive: &mut dyn Read, wanted: &str, out: &mut dyn Write) -> Result<bool, TarError> {
    let wanted = wanted.trim_start_matches("./");
    let mut header = [0u8; BLOCK];
    let mut long_name: Option<Vec<u8>> = None;
    loop {
        if !read_block(archive, &mut header)? || header.iter().all(|&b| b == 0) {
            return Ok(false);
        }
        let size = parse_size(&header[124..136])?;
        let kind = header[156];
        if kind == b'L' {
            // GNU long name: the data is the name of the next entry.
            let mut name = Vec::with_capacity(size as usize);
            archive.take(size).read_to_end(&mut name)?;
            skip(archive, padding(size))?;
            while name.last() == Some(&0) {
                name.pop();
            }
            long_name = Some(name);
            continue;
        }
        let name = match long_name.take() {
            Some(name) => name,
            None => header_name(&header),
        };
        let name = String::from_utf8_lossy(&name);
        if (kind == b'0' || kind == 0) && name.trim_start_matches("./") == wanted {
            let copied = io::copy(&mut archive.take(size), out)?;
            if copied != size {
                return Err(TarError::CutOff);
            }
            return Ok(true);
        }
        skip(archive, size + padding(size))?;
    }
}

fn header_name(header: &[u8; BLOCK]) -> Vec<u8> {
    let field = |range: std::ops::Range<usize>| {
        let bytes = &header[range];
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        bytes[..end].to_vec()
    };
    let name = field(0..100);
    let prefix = if &header[257..262] == b"ustar" { field(345..500) } else { Vec::new() };
    if prefix.is_empty() {
        name
    } else {
        let mut full = prefix;
        full.push(b'/');
        full.extend_from_slice(&name);
        full
    }
}

fn parse_size(field: &[u8]) -> Result<u64, TarError> {
    if field[0] & 0x80 != 0 {
        // base-256 (GNU, for sizes above 8 GiB)
        let mut value = u64::from(field[0] & 0x7f);
        for &b in &field[1..] {
            value = value.checked_mul(256).ok_or(TarError::BadHeader)? | u64::from(b);
        }
        return Ok(value);
    }
    let text = std::str::from_utf8(field).map_err(|_| TarError::BadHeader)?;
    let text = text.trim_matches(|c: char| c == '\0' || c == ' ');
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, 8).map_err(|_| TarError::BadHeader)
}

fn padding(size: u64) -> u64 {
    (BLOCK as u64 - size % BLOCK as u64) % BLOCK as u64
}

fn skip(archive: &mut dyn Read, count: u64) -> Result<(), TarError> {
    let skipped = io::copy(&mut archive.take(count), &mut io::sink())?;
    if skipped == count { Ok(()) } else { Err(TarError::CutOff) }
}

/// Reads a whole block; false at a clean end of the archive.
fn read_block(archive: &mut dyn Read, block: &mut [u8; BLOCK]) -> Result<bool, TarError> {
    let mut filled = 0;
    while filled < BLOCK {
        match archive.read(&mut block[filled..]) {
            Ok(0) if filled == 0 => return Ok(false),
            Ok(0) => return Err(TarError::CutOff),
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(true)
}
