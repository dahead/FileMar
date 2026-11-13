//! Just enough of tar to take regular files out of a `.tar.gz` update package: ustar names with prefix, GNU
//! long names, octal and base-256 sizes. Everything else is skipped.

use std::io::{self, Read, Write};

const BLOCK: usize = 512;

/// Copies the regular file `wanted` (path inside the archive, `./` ignored) from `archive` to `out`.
/// Returns false when the archive has no such file.
pub fn extract_one(archive: &mut dyn Read, wanted: &str, out: &mut dyn Write) -> io::Result<bool> {
    let wanted = wanted.trim_start_matches("./");
    let mut found = false;
    for_each_file(archive, &mut |name, size, entry| {
        if name == wanted {
            copy_entry(entry, size, out)?;
            found = true;
        }
        Ok(!found)
    })?;
    Ok(found)
}

/// Hands every regular file of `archive` to `visit` in one pass: its path (`./` taken off), its size and its data
/// (what `visit` does not read is skipped). Stops when `visit` returns false or the archive ends.
pub fn for_each_file(
    archive: &mut dyn Read,
    visit: &mut dyn FnMut(&str, u64, &mut dyn Read) -> io::Result<bool>,
) -> io::Result<()> {
    let mut header = [0u8; BLOCK];
    let mut long_name: Option<Vec<u8>> = None;
    loop {
        if !read_block(archive, &mut header)? || header.iter().all(|&b| b == 0) {
            return Ok(());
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
        if kind == b'0' || kind == 0 {
            let name = String::from_utf8_lossy(&name);
            let mut entry = archive.take(size);
            let more = visit(name.trim_start_matches("./"), size, &mut entry)?;
            let rest = entry.limit();
            skip(archive, rest + padding(size))?;
            if !more {
                return Ok(());
            }
        } else {
            skip(archive, size + padding(size))?;
        }
    }
}

/// Copies an entry of `size` bytes to `out`; an error if the archive ends before.
pub fn copy_entry(entry: &mut dyn Read, size: u64, out: &mut dyn Write) -> io::Result<()> {
    if io::copy(entry, out)? == size {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::UnexpectedEof, "tar entry is cut off"))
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

fn parse_size(field: &[u8]) -> io::Result<u64> {
    if field[0] & 0x80 != 0 {
        // base-256 (GNU, for sizes above 8 GiB)
        let mut value = u64::from(field[0] & 0x7f);
        for &b in &field[1..] {
            value = value.checked_mul(256).ok_or_else(bad_header)? | u64::from(b);
        }
        return Ok(value);
    }
    let text = std::str::from_utf8(field).map_err(|_| bad_header())?;
    let text = text.trim_matches(|c: char| c == '\0' || c == ' ');
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, 8).map_err(|_| bad_header())
}

fn bad_header() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "damaged tar header")
}

fn padding(size: u64) -> u64 {
    (BLOCK as u64 - size % BLOCK as u64) % BLOCK as u64
}

fn skip(archive: &mut dyn Read, count: u64) -> io::Result<()> {
    let skipped = io::copy(&mut archive.take(count), &mut io::sink())?;
    if skipped == count { Ok(()) } else { Err(io::Error::new(io::ErrorKind::UnexpectedEof, "tar archive is cut off")) }
}

/// Reads a whole block; false at a clean end of the archive.
fn read_block(archive: &mut dyn Read, block: &mut [u8; BLOCK]) -> io::Result<bool> {
    let mut filled = 0;
    while filled < BLOCK {
        match archive.read(&mut block[filled..]) {
            Ok(0) if filled == 0 => return Ok(false),
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "tar archive is cut off")),
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}
