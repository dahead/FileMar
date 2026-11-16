//! File types by content: the `mime/magic` files of shared-mime-info (byte patterns at offsets, with priorities),
//! for files whose name does not tell the type (a shell script or a PDF without an extension). Format: a
//! `MIME-Magic\0\n` header, then `[priority:type]` sections of rules `[indent]>offset=<u16 length><value>
//! [&<mask>][~word-size][+range]\n`; a rule with a greater indent is only checked when the one above it matched.

use std::io::Read;
use std::path::Path;

/// Never read more of a file than this (the rules of shared-mime-info reach about 19 KB into a file).
const MAX_EXTENT: usize = 64 * 1024;

/// How much of a file decides whether it is text when no rule matches.
const TEXT_SAMPLE: usize = 256;

#[derive(Default)]
pub struct Magic {
    /// Highest priority first; of equal priority, the more important folder's and the earlier section first.
    sections: Vec<Section>,
    /// How many bytes of a file the rules look at.
    extent: usize,
}

struct Section {
    priority: u32,
    mime: String,
    rules: Vec<Rule>,
}

struct Rule {
    indent: u32,
    offset: usize,
    value: Vec<u8>,
    mask: Option<Vec<u8>>,
    range: usize,
}

impl Magic {
    /// The rules of the `magic` files (most important first).
    pub fn load<'a>(files: impl IntoIterator<Item = &'a Path>) -> Magic {
        let mut magic = Magic::default();
        for file in files {
            if let Ok(data) = std::fs::read(file) {
                magic.add(&data);
            }
        }
        magic.sections.sort_by_key(|s| std::cmp::Reverse(s.priority));
        magic
    }

    /// Adds the sections of one `magic` file (ends at the first damaged rule; what was read stays).
    pub fn add(&mut self, data: &[u8]) {
        let Some(mut rest) = data.strip_prefix(b"MIME-Magic\0\n") else { return };
        while !rest.is_empty() {
            if rest[0] == b'[' {
                let Some(end) = rest.iter().position(|&b| b == b'\n') else { return };
                let header = String::from_utf8_lossy(&rest[1..end]);
                let Some((priority, mime)) = header.trim_end_matches(']').split_once(':') else { return };
                let priority = priority.parse().unwrap_or(50);
                self.sections.push(Section { priority, mime: mime.to_owned(), rules: Vec::new() });
                rest = &rest[end + 1..];
                continue;
            }
            let Some((rule, after)) = parse_rule(rest) else { return };
            self.extent = self.extent.max((rule.offset + rule.range + rule.value.len()).min(MAX_EXTENT));
            let Some(section) = self.sections.last_mut() else { return };
            section.rules.push(rule);
            rest = after;
        }
    }

    /// The type of `data` (the start of a file): the first matching section, else `None`.
    pub fn type_of(&self, data: &[u8]) -> Option<&str> {
        self.sections.iter().find(|s| any_match(&s.rules, data)).map(|s| s.mime.as_str())
    }

    /// The type of the file at `path` by its content; a file no rule knows is `text/plain` when its start reads
    /// as text (an empty file too: a new document), else `None`.
    pub fn type_of_file(&self, path: &Path) -> Option<&str> {
        use std::os::unix::fs::OpenOptionsExt as _;
        // Without blocking, and regular files only: a named pipe put in the file's place since it was checked must
        // not stop the worker.
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
            .open(path)
            .ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut data = Vec::with_capacity(self.extent.max(TEXT_SAMPLE));
        file.take(self.extent.max(TEXT_SAMPLE) as u64).read_to_end(&mut data).ok()?;
        self.type_of(&data).or_else(|| looks_like_text(&data[..data.len().min(TEXT_SAMPLE)]).then_some("text/plain"))
    }
}

/// One rule and the rest of the file after it.
fn parse_rule(data: &[u8]) -> Option<(Rule, &[u8])> {
    let (indent, rest) = number(data);
    let rest = rest.strip_prefix(b">")?;
    let (offset, rest) = number(rest);
    let rest = rest.strip_prefix(b"=")?;
    let len = u16::from_be_bytes([*rest.first()?, *rest.get(1)?]) as usize;
    let mut value = rest.get(2..2 + len)?.to_vec();
    let mut rest = &rest[2 + len..];
    let mut mask = None;
    if let Some(after) = rest.strip_prefix(b"&") {
        mask = Some(after.get(..len)?.to_vec());
        rest = &after[len..];
    }
    let mut word = 1;
    if let Some(after) = rest.strip_prefix(b"~") {
        let (size, after) = number(after);
        (word, rest) = (size.unwrap_or(1), after);
    }
    let mut range = 1;
    if let Some(after) = rest.strip_prefix(b"+") {
        let (length, after) = number(after);
        (range, rest) = (length.unwrap_or(1), after);
    }
    let rest = rest.strip_prefix(b"\n")?;
    // Values of multi-byte words are stored big-endian; files written on this machine hold them in its order.
    if cfg!(target_endian = "little") && matches!(word, 2 | 4) && len.is_multiple_of(word) {
        value.chunks_mut(word).for_each(<[u8]>::reverse);
        if let Some(mask) = mask.as_mut() {
            mask.chunks_mut(word).for_each(<[u8]>::reverse);
        }
    }
    let indent = indent.unwrap_or(0) as u32;
    Some((Rule { indent, offset: offset?, value, mask, range: range.max(1) }, rest))
}

/// A decimal number at the start of `data` (`None` when there is none) and what follows it.
fn number(data: &[u8]) -> (Option<usize>, &[u8]) {
    let digits = data.iter().take_while(|b| b.is_ascii_digit()).count();
    let value = std::str::from_utf8(&data[..digits]).ok().and_then(|s| s.parse().ok());
    (value, &data[digits..])
}

impl Rule {
    fn matches(&self, data: &[u8]) -> bool {
        let len = self.value.len();
        (self.offset..self.offset + self.range).any(|start| {
            let Some(window) = data.get(start..start + len) else { return false };
            match &self.mask {
                None => window == self.value.as_slice(),
                Some(mask) => window.iter().zip(&self.value).zip(mask).all(|((d, v), m)| d & m == v & m),
            }
        })
    }
}

/// Whether any rule of one level matches together with, if it has any, one chain of the rules below it.
fn any_match(rules: &[Rule], data: &[u8]) -> bool {
    let mut i = 0;
    while i < rules.len() {
        let level = rules[i].indent;
        let end = rules[i + 1..].iter().position(|r| r.indent <= level).map_or(rules.len(), |p| i + 1 + p);
        let below = &rules[i + 1..end];
        if rules[i].matches(data) && (below.is_empty() || any_match(below, data)) {
            return true;
        }
        i = end;
    }
    false
}

/// UTF-8 (a character cut off at the end counts) without control characters other than tab, line breaks, form
/// feed and escape (colored text).
fn looks_like_text(data: &[u8]) -> bool {
    let valid = match std::str::from_utf8(data) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none(),
    };
    valid && data.iter().all(|&b| b >= 0x20 || matches!(b, b'\t' | b'\n' | b'\r' | 0x0c | 0x1b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule line of the magic format.
    fn rule(indent: &str, offset: usize, value: &[u8], suffix: &[u8]) -> Vec<u8> {
        let mut line = format!("{indent}>{offset}=").into_bytes();
        line.extend((value.len() as u16).to_be_bytes());
        line.extend(value);
        line.extend(suffix);
        line.push(b'\n');
        line
    }

    fn sample() -> Magic {
        let mut data = b"MIME-Magic\0\n[80:application/pdf]\n".to_vec();
        data.extend(rule("", 0, b"%PDF-", b"+1024"));
        data.extend(b"[50:text/x-shellscript]\n");
        data.extend(rule("", 0, b"#!", b""));
        data.extend(rule("1", 2, b"/bin/sh", b"+15"));
        data.extend(rule("1", 2, b"/bin/bash", b"+15"));
        let mut magic = Magic::default();
        magic.add(&data);
        magic.sections.sort_by_key(|s| std::cmp::Reverse(s.priority));
        magic
    }

    #[test]
    fn rules_with_ranges_and_levels() {
        let magic = sample();
        assert_eq!(magic.type_of(b"#! /bin/bash\necho hi\n"), Some("text/x-shellscript"));
        assert_eq!(magic.type_of(b"#!/usr/bin/python3\n"), None, "the level below #! must match too");
        assert_eq!(magic.type_of(b"\n\n%PDF-1.7"), Some("application/pdf"));
        assert_eq!(magic.extent, 1024 + 5);
    }

    #[test]
    fn masks_and_word_sizes() {
        let mut data = b"MIME-Magic\0\n[50:x/masked]\n".to_vec();
        data.extend(rule("", 0, b"AB", b"&\xff\xdf"));
        data.extend(b"[50:x/word]\n");
        data.extend(rule("", 0, &[0x12, 0x34], b"~2"));
        let mut magic = Magic::default();
        magic.add(&data);
        assert_eq!(magic.type_of(b"Ab"), Some("x/masked"), "the mask ignores the case bit");
        let native = if cfg!(target_endian = "little") { [0x34, 0x12] } else { [0x12, 0x34] };
        assert_eq!(magic.type_of(&native), Some("x/word"));
    }

    #[test]
    fn text_without_a_rule() {
        assert!(looks_like_text(b"all: build\n\tcargo build\n"));
        assert!(looks_like_text("Grüße".as_bytes()));
        assert!(looks_like_text(&"ü".as_bytes()[..1]), "a character cut off by the sample");
        assert!(!looks_like_text(b"\x7fELF\x02\x01\x01\0"));
    }

    /// The real database of this system, when it has one.
    #[test]
    fn system_database_knows_shell_scripts() {
        let file = Path::new("/usr/share/mime/magic");
        if !file.is_file() {
            return;
        }
        let magic = Magic::load([file]);
        let mime = magic.type_of(b"#!/bin/sh\necho hi\n").unwrap();
        assert!(mime.ends_with("shellscript"), "{mime}");
    }
}
