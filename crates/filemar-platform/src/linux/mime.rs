//! MIME types from the shared-mime-info database: name -> type (`mime/globs2`: whole names, extensions, other
//! patterns), content -> type (`mime/magic`, for names that tell nothing), type -> icon name (`mime/generic-icons`,
//! `mime/icons`), parent types (`mime/subclasses`) and type descriptions (`mime/<type>.xml`).

use super::mime_magic::Magic;
use super::xdg;
use std::borrow::{Borrow, Cow};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};

pub(crate) static DIRECTORY: MimeType = MimeType::fixed("inode/directory");
pub(crate) static UNKNOWN: MimeType = MimeType::fixed("application/octet-stream");
pub(crate) static PLAIN_TEXT: MimeType = MimeType::fixed("text/plain");
static FIFO: MimeType = MimeType::fixed("inode/fifo");
static SOCKET: MimeType = MimeType::fixed("inode/socket");
static BLOCK_DEVICE: MimeType = MimeType::fixed("inode/blockdevice");
static CHAR_DEVICE: MimeType = MimeType::fixed("inode/chardevice");

/// A MIME type (`text/x-rust`), as the database writes it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MimeType(Cow<'static, str>);

impl MimeType {
    const fn fixed(name: &'static str) -> MimeType {
        MimeType(Cow::Borrowed(name))
    }

    /// The type written `text` (`media/subtype`); `None` without a `/`.
    pub(crate) fn new(text: &str) -> Option<MimeType> {
        let text = text.trim();
        text.split_once('/').filter(|(m, s)| !m.is_empty() && !s.is_empty()).map(|_| MimeType(text.to_owned().into()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// The media part (`text` of `text/x-rust`).
    pub(crate) fn media(&self) -> &str {
        self.0.split('/').next().unwrap_or_default()
    }

    /// A text type: every one of them is also `text/plain`.
    pub(crate) fn is_text(&self) -> bool {
        self.media() == "text"
    }

    /// The icon theme name of the type itself (`text-x-rust`).
    fn icon_name(&self) -> String {
        self.0.replace('/', "-")
    }
}

/// Looked up by its text in the database's maps.
impl Borrow<str> for MimeType {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MimeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A type with the weight of the `globs2` line that gave it.
#[derive(Clone, Debug)]
struct Weighted {
    weight: u32,
    mime: MimeType,
}

/// Case of a file name pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    /// Matched against the lowercase name (the pattern is lowercase too).
    Ignored,
    /// `cs` flag: matched against the name as it is.
    Sensitive,
}

/// A file name pattern with wild cards (`*.so.[0-9]*`, `README*`).
#[derive(Clone, Debug)]
struct Glob {
    weight: u32,
    mime: MimeType,
    pattern: String,
    case: Case,
}

#[derive(Default)]
pub(crate) struct MimeDb {
    /// Lowercase extension (may contain dots, e.g. "tar.gz").
    by_ext: HashMap<String, Weighted>,
    /// Whole names (`Makefile`, `meson.build`), lowercase; `exact_names` for case-sensitive ones.
    names: HashMap<String, Weighted>,
    exact_names: HashMap<String, Weighted>,
    /// The other patterns.
    patterns: Vec<Glob>,
    /// Content rules, read on first use (only files whose name tells nothing need them).
    magic: OnceLock<Magic>,
    /// Icon theme names: the type's own and its generic one.
    icons: HashMap<MimeType, String>,
    generic_icons: HashMap<MimeType, String>,
    parents: HashMap<MimeType, Vec<MimeType>>,
    /// Descriptions already read from `mime/<type>.xml` (each file is read at most once).
    comments: Mutex<HashMap<MimeType, Option<String>>>,
}

impl MimeDb {
    pub(super) fn get() -> &'static MimeDb {
        // Process-wide: the system's MIME database, the same for every caller and thread. Bounded by the installed
        // types (the comments too, each read at most once).
        static DB: OnceLock<MimeDb> = OnceLock::new();
        DB.get_or_init(|| {
            let mut db = MimeDb::default();
            // Least important first, so more important directories overwrite.
            for dir in xdg::data_dirs().iter().rev().map(|d| d.join("mime")) {
                let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
                db.add_globs(&read("globs2"));
                parse_pairs(&read("icons"), &mut db.icons);
                parse_pairs(&read("generic-icons"), &mut db.generic_icons);
                for (child, parent) in read("subclasses").lines().filter_map(|l| l.split_once(' ')) {
                    if let (Some(child), Some(parent)) = (MimeType::new(child), MimeType::new(parent)) {
                        db.parents.entry(child).or_default().push(parent);
                    }
                }
            }
            db
        })
    }

    /// `weight:type:glob[:flags]` lines (flag `cs`: the pattern is case-sensitive) of one `globs2` file. Within the
    /// file the first of two lines with the same weight wins (shared-mime-info: `application/json` before
    /// `application/schema+json` for `*.json`); a later file, from a more important folder, overwrites on equal weight.
    pub(crate) fn add_globs(&mut self, text: &str) {
        let mut file: [HashMap<String, Weighted>; 3] = Default::default();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = line.split(':');
            let (Some(weight), Some(mime), Some(glob)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let Some(mime) = MimeType::new(mime) else { continue };
            let case = match parts.next().is_some_and(|flags| flags.split(',').any(|f| f == "cs")) {
                true => Case::Sensitive,
                false => Case::Ignored,
            };
            let weight = weight.parse().unwrap_or(50);
            let wild = |s: &str| s.contains(['*', '?', '[']);
            let (map, key) = match glob.strip_prefix("*.") {
                Some(ext) if !wild(ext) => (0, ext.to_lowercase()),
                _ if wild(glob) => {
                    let pattern = if case == Case::Sensitive { glob.to_owned() } else { glob.to_lowercase() };
                    self.patterns.push(Glob { weight, mime, pattern, case });
                    continue;
                }
                _ if case == Case::Sensitive => (1, glob.to_owned()),
                _ => (2, glob.to_lowercase()),
            };
            // The first line of a weight wins within the file.
            match file[map].entry(key) {
                Entry::Occupied(mut e) if weight > e.get().weight => *e.get_mut() = Weighted { weight, mime },
                Entry::Occupied(_) => {}
                Entry::Vacant(e) => {
                    e.insert(Weighted { weight, mime });
                }
            }
        }
        let [by_ext, exact_names, names] = file;
        for (map, file) in [(&mut self.by_ext, by_ext), (&mut self.exact_names, exact_names), (&mut self.names, names)]
        {
            for (key, found) in file {
                match map.entry(key) {
                    Entry::Occupied(mut e) if found.weight >= e.get().weight => *e.get_mut() = found,
                    Entry::Occupied(_) => {}
                    Entry::Vacant(e) => {
                        e.insert(found);
                    }
                }
            }
        }
    }

    /// Type of a file name, as the standard orders it: a whole name (`Makefile`), then the longest matching
    /// extension ("a.tar.gz" -> tar.gz), then the other patterns (the highest weight, then the longest pattern).
    pub(crate) fn type_for_name(&self, name: &str) -> &MimeType {
        let lower = name.to_lowercase();
        if let Some(found) = self.exact_names.get(name).or_else(|| self.names.get(&lower)) {
            return &found.mime;
        }
        let mut rest = lower.as_str();
        while let Some(dot) = rest.find('.') {
            rest = &rest[dot + 1..];
            if let Some(found) = self.by_ext.get(rest) {
                return &found.mime;
            }
        }
        let matching = self.patterns.iter().filter(|g| {
            let name = if g.case == Case::Sensitive { name } else { &lower };
            glob_match(&g.pattern, name)
        });
        matching.max_by_key(|g| (g.weight, g.pattern.len())).map_or(&UNKNOWN, |g| &g.mime)
    }

    /// Type of a file: by its name, else by its content (read only then; a file filemar cannot read stays
    /// unknown). For single files ("Open with"), not for whole folders.
    pub(crate) fn type_for_path(&self, path: &Path) -> &MimeType {
        use std::os::unix::fs::FileTypeExt as _;
        // Special files are never opened: reading a named pipe or a device blocks or has effects.
        if let Ok(kind) = std::fs::metadata(path).map(|m| m.file_type()) {
            let special = [
                (kind.is_dir(), &DIRECTORY),
                (kind.is_fifo(), &FIFO),
                (kind.is_socket(), &SOCKET),
                (kind.is_block_device(), &BLOCK_DEVICE),
                (kind.is_char_device(), &CHAR_DEVICE),
            ];
            if let Some(&(_, mime)) = special.iter().find(|(is, _)| *is) {
                return mime;
            }
        }
        let by_name = path.file_name().map_or(&UNKNOWN, |n| self.type_for_name(&n.to_string_lossy()));
        if *by_name != UNKNOWN {
            return by_name;
        }
        self.magic().type_of_file(path).unwrap_or(&UNKNOWN)
    }

    fn magic(&self) -> &Magic {
        self.magic.get_or_init(|| {
            let files: Vec<_> = xdg::data_dirs().iter().map(|d| d.join("mime/magic")).collect();
            Magic::load(files.iter().map(|f| f.as_path()))
        })
    }

    pub(crate) fn type_for_ext(&self, ext: &str) -> &MimeType {
        self.by_ext.get(ext).map_or(&UNKNOWN, |found| &found.mime)
    }

    /// Direct parent types (`text/x-rust` -> `text/plain`); every text type is also `text/plain`.
    pub(super) fn parents<'a>(&'a self, mime: &MimeType) -> Vec<&'a MimeType> {
        let mut result: Vec<&MimeType> = self.parents.get(mime).map(|p| p.iter().collect()).unwrap_or_default();
        if mime.is_text() && *mime != PLAIN_TEXT && !result.contains(&&PLAIN_TEXT) {
            result.push(&PLAIN_TEXT);
        }
        result
    }

    /// Icon names to try, best first: specific icon, `type-subtype`, generic icon, `media-x-generic`.
    pub(crate) fn icon_names(&self, mime: &MimeType) -> Vec<String> {
        let mut names = Vec::new();
        if *mime == DIRECTORY {
            return vec!["folder".into(), "inode-directory".into()];
        }
        if let Some(icon) = self.icons.get(mime) {
            names.push(icon.clone());
        }
        names.push(mime.icon_name());
        if let Some(icon) = self.generic_icons.get(mime) {
            names.push(icon.clone());
        }
        names.push(format!("{}-x-generic", mime.media()));
        names.extend(["text-x-generic".into(), "unknown".into()]);
        names
    }

    /// Description of a type in the user's language ("Rust source code", "Rust-Quelltext").
    pub(super) fn comment(&self, mime: &MimeType) -> Option<String> {
        let comments = || self.comments.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = comments().get(mime) {
            return known.clone();
        }
        let langs = xdg::languages();
        let comment = xdg::data_dirs().iter().find_map(|dir| {
            let xml = std::fs::read_to_string(dir.join("mime").join(format!("{mime}.xml"))).ok()?;
            comment_from_xml(&xml, &langs)
        });
        comments().insert(mime.clone(), comment.clone());
        comment
    }
}

/// Shell-style pattern match: `*` any run, `?` one character, `[…]` one of a set (`a-z` ranges, `!` / `^`
/// negates).
fn glob_match(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    // Where the last `*` was and where in the name it stood; backtracking to it handles every star.
    let (mut pi, mut ni, mut star) = (0, 0, None);
    while ni < n.len() {
        let step = match p.get(pi) {
            Some('*') => {
                star = Some((pi, ni));
                pi += 1;
                continue;
            }
            Some('?') => Some(1),
            Some('[') => class_match(&p[pi..], n[ni]),
            Some(&c) => (c == n[ni]).then_some(1),
            None => None,
        };
        match (step, star) {
            (Some(len), _) => {
                pi += len;
                ni += 1;
            }
            (None, Some((star_p, star_n))) => {
                pi = star_p + 1;
                ni = star_n + 1;
                star = Some((star_p, star_n + 1));
            }
            (None, None) => return false,
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// The length of a `[…]` class at the start of `p` when it holds `c`; `None` when it does not (or is not closed).
fn class_match(p: &[char], c: char) -> Option<usize> {
    let negated = matches!(p.get(1), Some('!' | '^'));
    let mut i = if negated { 2 } else { 1 };
    let mut found = false;
    let mut first = true;
    while let Some(&x) = p.get(i) {
        if x == ']' && !first {
            return (found != negated).then_some(i + 1);
        }
        if p.get(i + 1) == Some(&'-') && p.get(i + 2).is_some_and(|&e| e != ']') {
            found |= (x..=p[i + 2]).contains(&c);
            i += 3;
        } else {
            found |= x == c;
            i += 1;
        }
        first = false;
    }
    None
}

fn parse_pairs(text: &str, map: &mut HashMap<MimeType, String>) {
    for (key, value) in text.lines().filter_map(|l| l.split_once(':')) {
        if let Some(mime) = MimeType::new(key) {
            map.insert(mime, value.to_owned());
        }
    }
}

/// `<comment xml:lang="de">...</comment>` for the first matching language, else the unlocalized `<comment>`.
pub(crate) fn comment_from_xml(xml: &str, langs: &[String]) -> Option<String> {
    let mut fallback = None;
    let mut rest = xml;
    while let Some(start) = rest.find("<comment") {
        let after = &rest[start + 8..];
        let (attrs, body) = after.split_once('>')?;
        let text = body.split("</comment>").next()?;
        let lang = attrs.split("xml:lang=\"").nth(1).and_then(|l| l.split('"').next());
        match lang {
            None if fallback.is_none() => fallback = Some(unescape(text)),
            Some(l) if langs.iter().any(|want| want == l) => return Some(unescape(text)),
            _ => {}
        }
        rest = &after[attrs.len()..];
    }
    fallback
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}
