//! Finding texts in the lines of one file with bounded memory. A line is read in pieces of at most [`PIECE`]
//! bytes: a file that is one long line (minified JSON, a log without line breaks) never sits in memory whole. The
//! end of a piece stays in the buffer for the next one, so a match across the cut is still found. UTF-16 files are
//! turned into UTF-8 on the way ([`Utf16Reader`]), piece by piece as well.

use super::{ContentQuery, LineMatch};
use std::io::{self, BufRead};
use std::num::NonZeroUsize;

const SNIPPET_CHARS: usize = 200;
const SNIPPET_LEAD: usize = 60;

/// Bytes of one line searched at once.
pub(crate) const PIECE: usize = 64 * 1024;
/// Bytes of UTF-16 turned into UTF-8 at once.
const UTF16_BLOCK: usize = 64 * 1024;

/// One search text, prepared once per search.
struct Needle {
    lower: String,
    ascii: bool,
    finder: memchr::memmem::Finder<'static>,
    /// Non-ASCII texts compare character by character, with a final sigma counting as a sigma (the lowercasing of
    /// whole strings turns a word's last Σ into ς, character by character it stays σ).
    folded: String,
}

fn fold(c: char) -> impl Iterator<Item = char> {
    char::to_lowercase(c).map(|c| if c == 'ς' { 'σ' } else { c })
}

impl Needle {
    /// `lower`: the search text in lowercase.
    fn new(lower: &str) -> Needle {
        let ascii = lower.is_ascii();
        let folded: String = if ascii { String::new() } else { lower.chars().flat_map(fold).collect() };
        Needle {
            lower: lower.to_owned(),
            ascii,
            finder: memchr::memmem::Finder::new(lower.as_bytes()).into_owned(),
            folded,
        }
    }
}

/// The texts of a [`ContentQuery`], prepared once per search.
pub(crate) struct Needles {
    /// Every text once, however many alternatives name it.
    needles: Vec<Needle>,
    /// Per alternative, the indexes of its texts in `needles`.
    alternatives: Vec<Vec<usize>>,
    /// Some texts are ASCII (compared against the line lowered byte by byte).
    ascii: bool,
    /// Some texts are not ASCII (compared against the line folded character by character).
    folded: bool,
    /// Bytes kept from the end of a piece: a match of the longest text spans at most this many source bytes, plus
    /// three for a character cut at the edge.
    overlap: usize,
}

impl Needles {
    pub(super) fn new(query: &ContentQuery) -> Needles {
        let mut needles: Vec<Needle> = Vec::new();
        let mut index = |text: &str| match needles.iter().position(|n| n.lower == text) {
            Some(i) => i,
            None => {
                needles.push(Needle::new(text));
                needles.len() - 1
            }
        };
        let alternatives: Vec<Vec<usize>> =
            query.alternatives().iter().map(|all| all.texts().iter().map(|t| index(t)).collect()).collect();
        Needles {
            ascii: needles.iter().any(|n| n.ascii),
            folded: needles.iter().any(|n| !n.ascii),
            overlap: needles.iter().map(|n| 4 * n.lower.chars().count() + 3).max().unwrap_or(3),
            needles,
            alternatives,
        }
    }

    /// The first line of an alternative whose texts `first` (per needle, its first line in the file) all holds; of
    /// several such alternatives the one whose line comes first.
    fn satisfied(&self, first: &[Option<LineMatch>]) -> Option<LineMatch> {
        self.alternatives
            .iter()
            .filter_map(|all| {
                let lines: Option<Vec<&LineMatch>> = all.iter().map(|&i| first[i].as_ref()).collect();
                lines?.into_iter().min_by_key(|m| m.line)
            })
            .min_by_key(|m| m.line)
            .cloned()
    }
}

/// Buffers of one search thread, kept from file to file.
#[derive(Default)]
pub(crate) struct Scanner {
    line: Vec<u8>,
    lower: Vec<u8>,
    lower_text: String,
    /// Per needle, the first line of the current file that contains it.
    first: Vec<Option<LineMatch>>,
}

impl Scanner {
    /// The first line of `file` belonging to an alternative of the needles whose texts are all in the file.
    pub(super) fn find(&mut self, file: &mut impl BufRead, needles: &Needles) -> io::Result<Option<LineMatch>> {
        // Room for a piece and the overlap, so the buffers never grow past it by doubling.
        self.line.reserve(PIECE + needles.overlap);
        if needles.ascii {
            self.lower.reserve(PIECE + needles.overlap);
        }
        self.first.clear();
        self.first.resize(needles.needles.len(), None);
        // The line the buffer holds (a piece of).
        let mut number = NonZeroUsize::MIN;
        // The buffer goes on with a line whose start was searched already.
        let mut continued = false;
        loop {
            if continued {
                let mut cut = self.line.len().saturating_sub(needles.overlap);
                while self.line.get(cut).is_some_and(|b| b & 0xC0 == 0x80) {
                    cut += 1;
                }
                self.line.drain(..cut);
            } else {
                self.line.clear();
            }
            let before = self.line.len();
            let ended = read_piece(file, &mut self.line, PIECE)?;
            if self.line.len() == before {
                return Ok(None);
            }
            if self.note_hits(needles, number, continued, ended)
                && let Some(found) = needles.satisfied(&self.first)
            {
                return Ok(Some(found));
            }
            if ended {
                number = number.saturating_add(1);
            }
            continued = !ended;
        }
    }

    /// Notes line `number` as the first of each needle not seen yet in the file that the buffer contains. Returns
    /// whether there was one.
    fn note_hits(&mut self, needles: &Needles, number: NonZeroUsize, continued: bool, ended: bool) -> bool {
        if needles.ascii {
            self.lower.clear();
            self.lower.extend(self.line.iter().map(u8::to_ascii_lowercase));
        }
        if needles.folded {
            self.lower_text.clear();
            self.lower_text.extend(String::from_utf8_lossy(&self.line).chars().flat_map(fold));
        }
        let mut any = false;
        for (needle, first) in needles.needles.iter().zip(self.first.iter_mut()) {
            let found = first.is_none()
                && match needle.ascii {
                    true => needle.finder.find(&self.lower).is_some(),
                    false => self.lower_text.contains(&needle.folded),
                };
            if found {
                let text = String::from_utf8_lossy(&self.line);
                let mut snippet = snippet(text.trim(), &needle.lower);
                if continued && !snippet.starts_with('…') {
                    snippet.insert(0, '…');
                }
                if !ended && !snippet.ends_with('…') {
                    snippet.push('…');
                }
                *first = Some(LineMatch { line: number, snippet });
                any = true;
            }
        }
        any
    }
}

/// Appends the rest of the current line to `out`, at most `max` bytes. Returns whether the line ended (a line
/// break or the end of the file).
fn read_piece(file: &mut impl BufRead, out: &mut Vec<u8>, max: usize) -> io::Result<bool> {
    let mut left = max;
    loop {
        let buf = file.fill_buf()?;
        if buf.is_empty() {
            return Ok(true);
        }
        let take = buf.len().min(left);
        if let Some(i) = memchr::memchr(b'\n', &buf[..take]) {
            out.extend_from_slice(&buf[..=i]);
            file.consume(i + 1);
            return Ok(true);
        }
        out.extend_from_slice(&buf[..take]);
        file.consume(take);
        left -= take;
        if left == 0 {
            return Ok(false);
        }
    }
}

/// UTF-16 (after its byte order mark) read as UTF-8. Invalid units become U+FFFD.
pub(crate) struct Utf16Reader<R> {
    inner: R,
    big_endian: bool,
    /// Bytes read but not decoded yet: an odd byte, a high surrogate waiting for its pair.
    raw: Vec<u8>,
    out: Vec<u8>,
    pos: usize,
}

impl<R: BufRead> Utf16Reader<R> {
    pub(super) fn new(inner: R, big_endian: bool) -> Self {
        Utf16Reader { inner, big_endian, raw: Vec::new(), out: Vec::new(), pos: 0 }
    }

    fn refill(&mut self) -> io::Result<()> {
        self.out.clear();
        self.pos = 0;
        while self.out.is_empty() {
            let buf = self.inner.fill_buf()?;
            if buf.is_empty() {
                if !self.raw.is_empty() {
                    self.raw.clear();
                    self.out.extend_from_slice(char::REPLACEMENT_CHARACTER.encode_utf8(&mut [0; 4]).as_bytes());
                }
                return Ok(());
            }
            let n = buf.len().min(UTF16_BLOCK);
            self.raw.extend_from_slice(&buf[..n]);
            self.inner.consume(n);
            let big_endian = self.big_endian;
            let unit = |c: &[u8; 2]| if big_endian { u16::from_be_bytes(*c) } else { u16::from_le_bytes(*c) };
            let mut units = self.raw.as_chunks::<2>().0.len();
            // A high surrogate at the end waits for the unit after it.
            if units > 0 && (0xD800..0xDC00).contains(&unit(&self.raw.as_chunks::<2>().0[units - 1])) {
                units -= 1;
            }
            let decoded = char::decode_utf16(self.raw.as_chunks::<2>().0[..units].iter().map(unit));
            for c in decoded {
                let c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
                self.out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            }
            self.raw.drain(..units * 2);
        }
        Ok(())
    }
}

impl<R: BufRead> io::Read for Utf16Reader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let available = self.fill_buf()?;
        let n = available.len().min(buf.len());
        buf[..n].copy_from_slice(&available[..n]);
        self.consume(n);
        Ok(n)
    }
}

impl<R: BufRead> BufRead for Utf16Reader<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.pos == self.out.len() {
            self.refill()?;
        }
        Ok(&self.out[self.pos..])
    }

    fn consume(&mut self, amount: usize) {
        self.pos = (self.pos + amount).min(self.out.len());
    }
}

/// The line, or for lines over 200 characters a 200-character window starting 60 before the match.
pub(crate) fn snippet(line: &str, term_lower: &str) -> String {
    let count = line.chars().count();
    if count <= SNIPPET_CHARS {
        return line.to_owned();
    }
    let lowered = line.to_lowercase();
    let match_char = lowered.find(term_lower).map_or(0, |byte| lowered[..byte].chars().count());
    let start = match_char.saturating_sub(SNIPPET_LEAD).min(count - SNIPPET_CHARS);
    let window: String = line.chars().skip(start).take(SNIPPET_CHARS).collect();
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if start + SNIPPET_CHARS < count { "…" } else { "" };
    format!("{prefix}{window}{suffix}")
}
