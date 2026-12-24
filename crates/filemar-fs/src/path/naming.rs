//! File name rules: splitting into stem and extension ([`NameShape`]), free names ("name (2).ext", "name - Copy.ext")
//! and validity checks. The platform layer chooses the [`NameRules`].

use crate::listing::ItemKind;
use std::ffi::{OsStr, OsString};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Whether a name has an extension to keep apart from its stem (a file's) or is one whole (a folder's, a tag's).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NameShape {
    /// Stem and extension: `report.txt`. A name whose only dot is its first character (`.bashrc`) has no extension.
    File,
    /// One whole: a folder's name keeps its dots (`photos.2024`).
    Whole,
}

impl NameShape {
    /// The shape of the name of an item of kind `kind`: a folder and a link to one are whole.
    pub fn of(kind: ItemKind) -> NameShape {
        if kind.is_folder() { NameShape::Whole } else { NameShape::File }
    }

    /// `name` split into stem and extension.
    pub fn split(self, name: &str) -> NameParts<'_> {
        let at = match self {
            NameShape::File => name.rfind('.').filter(|&p| p > 0),
            NameShape::Whole => None,
        };
        let (stem, ext) = name.split_at(at.unwrap_or(name.len()));
        NameParts { stem, ext }
    }

    /// [`NameShape::split`] for an OS name: split at its last ASCII dot, which is a dot whatever the rest of the
    /// name is.
    fn split_os(self, name: &OsStr) -> (&OsStr, &OsStr) {
        let bytes = name.as_encoded_bytes();
        let at = match self {
            NameShape::File => bytes.iter().rposition(|&b| b == b'.').filter(|&p| p > 0),
            NameShape::Whole => None,
        };
        let (stem, ext) = bytes.split_at(at.unwrap_or(bytes.len()));
        // SAFETY: both halves come from `name` and are split at its end or right before an ASCII character, which
        // the contract of `from_encoded_bytes_unchecked` allows.
        unsafe { (OsStr::from_encoded_bytes_unchecked(stem), OsStr::from_encoded_bytes_unchecked(ext)) }
    }
}

/// A name's stem and its extension with the dot (`.txt`; empty when it has none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameParts<'a> {
    pub stem: &'a str,
    pub ext: &'a str,
}

/// The part of `name` a rename field selects: the name without its extension first (`current` is `None`), then on
/// each further F2 the next of: the whole name, only the caret at the end, the name without its extension again
/// (like Explorer's first selection, cycled like Nautilus). Steps that select the same as `current` are skipped,
/// so a folder or a name without extension switches between the whole name and the caret. Byte offsets.
pub fn rename_selection(name: &str, shape: NameShape, current: Option<Range<usize>>) -> Range<usize> {
    let (stem, end) = (shape.split(name).stem.len(), name.len());
    let steps = [0..stem, 0..end, end..end];
    let Some(current) = current else { return steps[0].clone() };
    let next = steps.iter().position(|s| *s == current).map_or(0, |i| i + 1);
    steps.iter().cycle().skip(next).take(steps.len()).find(|s| **s != current).unwrap_or(&steps[0]).clone()
}

/// How a copy in the same folder is named: the text around the original name's stem, from `ops.copy_name`
/// ("{} - Copy").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyMark {
    pub before: &'static str,
    pub after: &'static str,
}

impl CopyMark {
    /// The mark of the current language.
    pub fn current() -> CopyMark {
        CopyMark::parse(filemar_i18n::t("ops.copy_name"))
    }

    /// The marks of every embedded language, English first: a copy made in any of them is recognized.
    pub fn all() -> impl Iterator<Item = CopyMark> {
        filemar_i18n::Language::all().map(|language| CopyMark::parse(language.text("ops.copy_name")))
    }

    /// The mark of the text `text` of `ops.copy_name` (a text without `{}` goes after the stem).
    fn parse(text: &'static str) -> CopyMark {
        match text.split_once("{}") {
            Some((before, after)) => CopyMark { before, after },
            None => CopyMark { before: "", after: text },
        }
    }
}

/// Words other programs put before an original name to name a copy, lower case ("Copy of a.txt", "Kopie von
/// a.txt"). With [`FOREIGN_COPY_WORDS`] this is how Windows, macOS and the file managers on Linux name copies in
/// English and German, and filemar recognizes them whatever its own language.
pub const FOREIGN_COPY_PREFIXES: [&str; 2] = ["copy of", "kopie von"];

/// Words other programs put after an original name to name a copy, lower case ("a - Copy.txt", "a copy 2.txt", "a
/// (Kopie).txt"): how Windows, macOS and the file managers on Linux name copies in English and German, recognized
/// whatever filemar's own language.
pub const FOREIGN_COPY_WORDS: [&str; 2] = ["copy", "kopie"];

/// First free name for `name` (`exists` tells whether one is taken): without `mark` the name itself, else
/// `stem (2)ext`, `stem (3)ext`, ...; with `mark` `{before}stem{after}ext`, then `{before}stem{after} (2)ext`, ...
/// ("name - Copy.ext", "name - Copy (2).ext"). The name may be an OS name that is not valid Unicode (Linux); it is
/// kept byte for byte.
pub fn free_name(
    name: &OsStr,
    shape: NameShape,
    mark: Option<CopyMark>,
    mut exists: impl FnMut(&OsStr) -> bool,
) -> OsString {
    if mark.is_none() && !exists(name) {
        return name.to_owned();
    }
    let CopyMark { before, after } = mark.unwrap_or(CopyMark { before: "", after: "" });
    let (stem, ext) = shape.split_os(name);
    let join = |number: &str| {
        let mut joined = OsString::with_capacity(name.len() + before.len() + after.len() + number.len());
        joined.push(before);
        joined.push(stem);
        joined.push(after);
        joined.push(number);
        joined.push(ext);
        joined
    };
    if mark.is_some() {
        let first = join("");
        if !exists(&first) {
            return first;
        }
    }
    (2u32..).map(|n| join(&format!(" ({n})"))).find(|n| !exists(n)).expect("an unused name exists")
}

/// [`free_name`] in the local folder `dir`, as its full path.
pub fn unique_name(dir: &Path, name: impl AsRef<OsStr>, shape: NameShape, mark: Option<CopyMark>) -> PathBuf {
    dir.join(free_name(name.as_ref(), shape, mark, |n| exists(&dir.join(n))))
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Which names a file system accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameRules {
    /// Windows: besides `< > : " / \ | ? *`, control characters, reserved device names (CON, NUL, COM1, ...) and
    /// trailing dots and spaces.
    Windows,
    /// Linux, macOS and other POSIX systems: only `/` (and NUL) are invalid.
    Posix,
}

const WINDOWS_INVALID: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const POSIX_INVALID: &[char] = &['/'];
const WINDOWS_RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2",
    "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

impl NameRules {
    /// Why `name` cannot be used, or `None` if it is valid.
    pub fn problem(self, name: &str) -> Option<NameProblem> {
        if name.is_empty() || name == "." || name == ".." {
            return Some(NameProblem::Empty);
        }
        if name.chars().any(|c| self.is_invalid(c)) {
            return Some(NameProblem::InvalidCharacters);
        }
        match self {
            NameRules::Windows => {
                let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
                WINDOWS_RESERVED.contains(&stem.as_str()).then_some(NameProblem::Reserved)
            }
            NameRules::Posix => None,
        }
    }

    /// A name these rules accept, made from one that comes from elsewhere (another program's virtual files):
    /// invalid and control characters become `_`, (Windows) trailing dots and spaces go and a reserved device name
    /// gets a `_` in front; an empty result is `_`. A valid name stays as it is.
    pub fn make_valid(self, name: &str) -> String {
        let mut out: String = name.chars().map(|c| if self.is_invalid(c) { '_' } else { c }).collect();
        match self {
            NameRules::Windows => {
                out.truncate(out.trim_end_matches(['.', ' ']).len());
                if self.problem(&out) == Some(NameProblem::Reserved) {
                    out.insert(0, '_');
                }
            }
            NameRules::Posix => {}
        }
        if matches!(out.as_str(), "" | "." | "..") {
            return "_".to_owned();
        }
        out
    }

    /// Cleans a typed name: trims spaces and (on Windows) trailing dots.
    pub fn clean(self, name: &str) -> &str {
        let trimmed = name.trim();
        match self {
            NameRules::Windows => trimmed.trim_end_matches(['.', ' ']),
            NameRules::Posix => trimmed,
        }
    }

    /// Whether `c` may not appear in a name.
    fn is_invalid(self, c: char) -> bool {
        c == '\0'
            || match self {
                NameRules::Windows => (c as u32) < 32 || WINDOWS_INVALID.contains(&c),
                NameRules::Posix => POSIX_INVALID.contains(&c),
            }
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
        filemar_i18n::t(match self {
            NameProblem::Empty => filemar_i18n::tr_mark!("rename.empty_name"),
            NameProblem::InvalidCharacters => filemar_i18n::tr_mark!("rename.invalid_characters"),
            NameProblem::Reserved => filemar_i18n::tr_mark!("rename.reserved_name"),
        })
    }
}
