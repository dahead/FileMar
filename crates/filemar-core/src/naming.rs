//! File name rules: splitting into stem and extension, unique names ("name (2).ext", "name - Copy.ext")
//! and validity checks. The platform layer chooses the [`NameRules`].

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// Splits a file name into stem and extension (with the dot). Folders and names whose only dot is the
/// first character (".bashrc") have no extension.
pub fn split_name(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(p) if p > 0 => name.split_at(p),
        _ => (name, ""),
    }
}

/// First free name in `dir` for `name`: the name itself, else `stem{suffix}ext`, then `stem{suffix} (2)ext`, ...
/// With `suffix = ""` this gives "name (2).ext"; with " - Copy" it gives "name - Copy.ext", "name - Copy (2).ext".
/// The name may be an OS name that is not valid Unicode (Linux); it is kept byte for byte.
pub fn unique_name(dir: &Path, name: impl AsRef<OsStr>, is_dir: bool, suffix: &str) -> PathBuf {
    let name = name.as_ref();
    let candidate = dir.join(name);
    if suffix.is_empty() && !exists(&candidate) {
        return candidate;
    }
    let (stem, ext) = split_os_name(name, is_dir);
    let join = |number: &str| {
        let mut joined = OsString::with_capacity(name.len() + suffix.len() + number.len());
        joined.push(stem);
        joined.push(suffix);
        joined.push(number);
        joined.push(ext);
        dir.join(joined)
    };
    let first = join("");
    if !suffix.is_empty() && !exists(&first) {
        return first;
    }
    (2u32..).map(|n| join(&format!(" ({n})"))).find(|p| !exists(p)).expect("an unused name exists")
}

/// [`unique_name`] for a folder that is not on this computer (a server): `exists` tells whether a name is taken.
pub fn free_name(name: &str, is_dir: bool, suffix: &str, mut exists: impl FnMut(&str) -> bool) -> String {
    if suffix.is_empty() && !exists(name) {
        return name.to_owned();
    }
    let (stem, ext) = split_name(name, is_dir);
    let first = format!("{stem}{suffix}{ext}");
    if !suffix.is_empty() && !exists(&first) {
        return first;
    }
    (2u32..).map(|n| format!("{stem}{suffix} ({n}){ext}")).find(|n| !exists(n)).expect("an unused name exists")
}

/// [`split_name`] for an OS name: split at its last ASCII dot, which is a dot whatever the rest of the name is.
fn split_os_name(name: &OsStr, is_dir: bool) -> (&OsStr, &OsStr) {
    let bytes = name.as_encoded_bytes();
    match bytes.iter().rposition(|&b| b == b'.') {
        Some(p) if p > 0 && !is_dir => {
            let (stem, ext) = bytes.split_at(p);
            // SAFETY: both halves come from `name` and are split right before an ASCII character, which the
            // contract of `from_encoded_bytes_unchecked` allows.
            unsafe { (OsStr::from_encoded_bytes_unchecked(stem), OsStr::from_encoded_bytes_unchecked(ext)) }
        }
        _ => (name, OsStr::new("")),
    }
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Which names a file system accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameRules {
    pub invalid_chars: &'static [char],
    /// Windows: control characters, reserved device names (CON, NUL, COM1, ...) and trailing dots/spaces.
    pub windows_rules: bool,
}

const WINDOWS_INVALID: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const WINDOWS_RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2",
    "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

impl NameRules {
    pub const WINDOWS: NameRules = NameRules { invalid_chars: WINDOWS_INVALID, windows_rules: true };
    pub const POSIX: NameRules = NameRules { invalid_chars: &['/'], windows_rules: false };

    /// Why `name` cannot be used, or `None` if it is valid.
    pub fn problem(&self, name: &str) -> Option<NameProblem> {
        if name.is_empty() || name == "." || name == ".." {
            return Some(NameProblem::Empty);
        }
        if name.contains('\0') || name.contains(self.invalid_chars) {
            return Some(NameProblem::InvalidCharacters);
        }
        if self.windows_rules {
            if name.chars().any(|c| (c as u32) < 32) {
                return Some(NameProblem::InvalidCharacters);
            }
            let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
            if WINDOWS_RESERVED.contains(&stem.as_str()) {
                return Some(NameProblem::Reserved);
            }
        }
        None
    }

    /// A name these rules accept, made from one that comes from elsewhere (another program's virtual files):
    /// invalid and control characters become `_`, (Windows) trailing dots and spaces go and a reserved device name
    /// gets a `_` in front; an empty result is `_`. A valid name stays as it is.
    pub fn make_valid(&self, name: &str) -> String {
        let mut out: String = name
            .chars()
            .map(|c| {
                let control = self.windows_rules && (c as u32) < 32;
                if c == '\0' || control || self.invalid_chars.contains(&c) { '_' } else { c }
            })
            .collect();
        if self.windows_rules {
            out.truncate(out.trim_end_matches(['.', ' ']).len());
            if self.problem(&out) == Some(NameProblem::Reserved) {
                out.insert(0, '_');
            }
        }
        if matches!(out.as_str(), "" | "." | "..") {
            return "_".to_owned();
        }
        out
    }

    /// Cleans a typed name like FileMan does: trims spaces and (on Windows) trailing dots.
    pub fn clean<'a>(&self, name: &'a str) -> &'a str {
        let trimmed = name.trim();
        if self.windows_rules { trimmed.trim_end_matches(['.', ' ']) } else { trimmed }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    InvalidCharacters,
    Reserved,
}

impl NameProblem {
    /// The problem in the UI language.
    pub fn message(self) -> &'static str {
        crate::i18n::t(match self {
            NameProblem::Empty => crate::tr_mark!("rename.empty_name"),
            NameProblem::InvalidCharacters => crate::tr_mark!("rename.invalid_characters"),
            NameProblem::Reserved => crate::tr_mark!("rename.reserved_name"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One invalid name in another program's virtual files aborted the whole drop.
    #[test]
    fn names_from_elsewhere_are_made_valid() {
        let w = NameRules::WINDOWS;
        assert_eq!(w.make_valid("Report: Q3?.pdf"), "Report_ Q3_.pdf");
        assert_eq!(w.make_valid("notes. "), "notes");
        assert_eq!(w.make_valid("CON.txt"), "_CON.txt");
        assert_eq!(w.make_valid("tab\there"), "tab_here");
        assert_eq!(w.make_valid("..."), "_");
        assert_eq!(w.make_valid("fine name.txt"), "fine name.txt");
        for name in ["Report: Q3?.pdf", "notes. ", "CON.txt", "...", "a|b"] {
            assert_eq!(w.problem(&w.make_valid(name)), None, "{name}");
        }
        assert_eq!(NameRules::POSIX.make_valid("a:b."), "a:b.");
    }

    #[test]
    fn split() {
        assert_eq!(split_name("a.tar.gz", false), ("a.tar", ".gz"));
        assert_eq!(split_name(".bashrc", false), (".bashrc", ""));
        assert_eq!(split_name("my.dir", true), ("my.dir", ""));
        assert_eq!(split_name("noext", false), ("noext", ""));
    }

    #[test]
    fn unique_names() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(unique_name(d, "a.txt", false, ""), d.join("a.txt"));
        std::fs::write(d.join("a.txt"), "").unwrap();
        assert_eq!(unique_name(d, "a.txt", false, ""), d.join("a (2).txt"));
        assert_eq!(unique_name(d, "a.txt", false, " - Copy"), d.join("a - Copy.txt"));
        std::fs::write(d.join("a - Copy.txt"), "").unwrap();
        assert_eq!(unique_name(d, "a.txt", false, " - Copy"), d.join("a - Copy (2).txt"));
    }

    /// "Keep both" turned a name that is not valid Unicode into a lossy copy (another name than the source's).
    #[cfg(unix)]
    #[test]
    fn a_name_that_is_not_unicode_keeps_its_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let name = OsStr::from_bytes(b"caf\xe9.txt");
        std::fs::write(d.join(name), "").unwrap();
        assert_eq!(unique_name(d, name, false, ""), d.join(OsStr::from_bytes(b"caf\xe9 (2).txt")));
        assert_eq!(unique_name(d, name, false, " - Copy"), d.join(OsStr::from_bytes(b"caf\xe9 - Copy.txt")));
    }

    #[test]
    fn rules() {
        let w = NameRules::WINDOWS;
        assert_eq!(w.problem("a?b"), Some(NameProblem::InvalidCharacters));
        assert_eq!(w.problem("CON.txt"), Some(NameProblem::Reserved));
        assert_eq!(w.problem(""), Some(NameProblem::Empty));
        assert_eq!(w.problem("ok.txt"), None);
        assert_eq!(NameRules::POSIX.problem("a?b"), None);
        assert_eq!(NameRules::POSIX.problem("a/b"), Some(NameProblem::InvalidCharacters));
        assert_eq!(w.clean("  name.. "), "name");
    }
}
