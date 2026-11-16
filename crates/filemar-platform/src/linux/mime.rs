//! MIME types from the shared-mime-info database: name -> type (`mime/globs2`: whole names, extensions, other
//! patterns), content -> type (`mime/magic`, for names that tell nothing), type -> icon name (`mime/generic-icons`,
//! `mime/icons`), parent types (`mime/subclasses`) and type descriptions (`mime/<type>.xml`).

use super::mime_magic::Magic;
use super::xdg;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

pub const DIRECTORY: &str = "inode/directory";
pub const UNKNOWN: &str = "application/octet-stream";

#[derive(Default)]
pub struct MimeDb {
    /// Lowercase extension (may contain dots, e.g. "tar.gz") -> (weight, type).
    by_ext: HashMap<String, (u32, String)>,
    /// Whole names (`Makefile`, `meson.build`), lowercase -> (weight, type); `exact_names` for case-sensitive ones.
    names: HashMap<String, (u32, String)>,
    exact_names: HashMap<String, (u32, String)>,
    /// The other patterns (`*.so.[0-9]*`, `README*`): weight, type, pattern (lowercase unless case-sensitive).
    patterns: Vec<(u32, String, String, bool)>,
    /// Content rules, read on first use (only files whose name tells nothing need them).
    magic: OnceLock<Magic>,
    icons: HashMap<String, String>,
    generic_icons: HashMap<String, String>,
    parents: HashMap<String, Vec<String>>,
    /// Descriptions already read from `mime/<type>.xml` (each file is read at most once).
    comments: Mutex<HashMap<String, Option<String>>>,
}

impl MimeDb {
    pub fn get() -> &'static MimeDb {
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
                    db.parents.entry(child.to_owned()).or_default().push(parent.to_owned());
                }
            }
            db
        })
    }

    /// `weight:type:glob[:flags]` lines (flag `cs`: the pattern is case-sensitive).
    pub fn add_globs(&mut self, text: &str) {
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = line.split(':');
            let (Some(weight), Some(mime), Some(glob)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let case_sensitive = parts.next().is_some_and(|flags| flags.split(',').any(|f| f == "cs"));
            let weight = weight.parse().unwrap_or(50);
            let wild = |s: &str| s.contains(['*', '?', '[']);
            let (map, key) = match glob.strip_prefix("*.") {
                Some(ext) if !wild(ext) => (&mut self.by_ext, ext.to_lowercase()),
                _ if wild(glob) => {
                    let pattern = if case_sensitive { glob.to_owned() } else { glob.to_lowercase() };
                    self.patterns.push((weight, mime.to_owned(), pattern, case_sensitive));
                    continue;
                }
                _ if case_sensitive => (&mut self.exact_names, glob.to_owned()),
                _ => (&mut self.names, glob.to_lowercase()),
            };
            let entry = map.entry(key).or_insert((0, String::new()));
            if weight >= entry.0 {
                *entry = (weight, mime.to_owned());
            }
        }
    }

    /// Type of a file name, as the standard orders it: a whole name (`Makefile`), then the longest matching
    /// extension ("a.tar.gz" -> tar.gz), then the other patterns (the highest weight, then the longest pattern).
    pub fn type_for_name(&self, name: &str) -> &str {
        let lower = name.to_lowercase();
        if let Some((_, mime)) = self.exact_names.get(name).or_else(|| self.names.get(&lower)) {
            return mime;
        }
        let mut rest = lower.as_str();
        while let Some(dot) = rest.find('.') {
            rest = &rest[dot + 1..];
            if let Some((_, mime)) = self.by_ext.get(rest) {
                return mime;
            }
        }
        let matching =
            self.patterns.iter().filter(|(_, _, pattern, cs)| glob_match(pattern, if *cs { name } else { &lower }));
        matching.max_by_key(|(weight, _, pattern, _)| (*weight, pattern.len())).map_or(UNKNOWN, |(_, mime, _, _)| mime)
    }

    /// Type of a file: by its name, else by its content (read only then; a file filemar cannot read stays
    /// unknown). For single files ("Open with"), not for whole folders.
    pub fn type_for_path(&self, path: &Path) -> &str {
        use std::os::unix::fs::FileTypeExt as _;
        // Special files are never opened: reading a named pipe or a device blocks or has effects.
        if let Ok(kind) = std::fs::metadata(path).map(|m| m.file_type()) {
            let special = [
                (kind.is_dir(), DIRECTORY),
                (kind.is_fifo(), "inode/fifo"),
                (kind.is_socket(), "inode/socket"),
                (kind.is_block_device(), "inode/blockdevice"),
                (kind.is_char_device(), "inode/chardevice"),
            ];
            if let Some(&(_, mime)) = special.iter().find(|(is, _)| *is) {
                return mime;
            }
        }
        let by_name = path.file_name().map_or(UNKNOWN, |n| self.type_for_name(&n.to_string_lossy()));
        if by_name != UNKNOWN {
            return by_name;
        }
        self.magic().type_of_file(path).unwrap_or(UNKNOWN)
    }

    fn magic(&self) -> &Magic {
        self.magic.get_or_init(|| {
            let files: Vec<_> = xdg::data_dirs().iter().map(|d| d.join("mime/magic")).collect();
            Magic::load(files.iter().map(|f| f.as_path()))
        })
    }

    pub fn type_for_ext(&self, ext: &str) -> &str {
        self.by_ext.get(ext).map_or(UNKNOWN, |(_, m)| m.as_str())
    }

    /// Direct parent types (`text/x-rust` -> `text/plain`); every `text/*` is also `text/plain`.
    pub fn parents(&self, mime: &str) -> Vec<&str> {
        let mut result: Vec<&str> =
            self.parents.get(mime).map(|p| p.iter().map(String::as_str).collect()).unwrap_or_default();
        if mime.starts_with("text/") && mime != "text/plain" && !result.contains(&"text/plain") {
            result.push("text/plain");
        }
        result
    }

    /// Icon names to try, best first: specific icon, `type-subtype`, generic icon, `media-x-generic`.
    pub fn icon_names(&self, mime: &str) -> Vec<String> {
        let mut names = Vec::new();
        if mime == DIRECTORY {
            return vec!["folder".into(), "inode-directory".into()];
        }
        if let Some(icon) = self.icons.get(mime) {
            names.push(icon.clone());
        }
        names.push(mime.replace('/', "-"));
        if let Some(icon) = self.generic_icons.get(mime) {
            names.push(icon.clone());
        }
        let media = mime.split('/').next().unwrap_or("application");
        names.push(format!("{media}-x-generic"));
        names.extend(["text-x-generic".into(), "unknown".into()]);
        names
    }

    /// Description of a type in the user's language ("Rust source code", "Rust-Quelltext").
    pub fn comment(&self, mime: &str) -> Option<String> {
        if let Some(known) = self.comments.lock().unwrap().get(mime) {
            return known.clone();
        }
        let langs = xdg::languages();
        let comment = xdg::data_dirs().iter().find_map(|dir| {
            let xml = std::fs::read_to_string(dir.join("mime").join(format!("{mime}.xml"))).ok()?;
            comment_from_xml(&xml, &langs)
        });
        self.comments.lock().unwrap().insert(mime.to_owned(), comment.clone());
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

fn parse_pairs(text: &str, map: &mut HashMap<String, String>) {
    for (key, value) in text.lines().filter_map(|l| l.split_once(':')) {
        map.insert(key.to_owned(), value.to_owned());
    }
}

/// `<comment xml:lang="de">...</comment>` for the first matching language, else the unlocalized `<comment>`.
pub fn comment_from_xml(xml: &str, langs: &[String]) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_and_types() {
        let mut db = MimeDb::default();
        db.add_globs("# comment\n50:text/plain:*.txt\n50:application/gzip:*.gz\n55:application/x-compressed-tar:*.tar.gz\n10:text/x-readme:README*\n");
        assert_eq!(db.type_for_name("Notes.TXT"), "text/plain");
        assert_eq!(db.type_for_name("a.tar.gz"), "application/x-compressed-tar");
        assert_eq!(db.type_for_name("a.gz"), "application/gzip");
        assert_eq!(db.type_for_name("README"), "text/x-readme");
        assert_eq!(db.type_for_ext("gz"), "application/gzip");
        assert_eq!(db.icon_names("text/plain")[0], "text-plain");
        assert_eq!(db.parents("text/x-rust"), vec!["text/plain"]);
    }

    /// Only `*.ext` patterns were used: `Makefile` or `meson.build` had no type, a literal name lost to its
    /// extension (`todo.txt`).
    #[test]
    fn whole_names_and_other_patterns() {
        let mut db = MimeDb::default();
        db.add_globs("50:text/x-makefile:makefile\n50:text/x-meson:meson.build\n50:text/x-todo-txt:todo.txt\n50:text/plain:*.txt\n50:application/x-core:core:cs\n60:application/x-sharedlib:*.so.[0-9]*\n50:application/x-trash:*~\n50:application/x-troff-man:*.[1-9]\n");
        assert_eq!(db.type_for_name("Makefile"), "text/x-makefile");
        assert_eq!(db.type_for_name("meson.build"), "text/x-meson");
        assert_eq!(db.type_for_name("todo.txt"), "text/x-todo-txt");
        assert_eq!(db.type_for_name("notes.txt"), "text/plain");
        assert_eq!(db.type_for_name("core"), "application/x-core");
        assert_eq!(db.type_for_name("Core"), UNKNOWN, "case-sensitive");
        assert_eq!(db.type_for_name("libz.so.1.3"), "application/x-sharedlib");
        assert_eq!(db.type_for_name("draft.odt~"), "application/x-trash");
        assert_eq!(db.type_for_name("ls.1"), "application/x-troff-man");
        assert_eq!(db.type_for_name("ls.x"), UNKNOWN);
    }

    #[test]
    fn glob_patterns() {
        assert!(glob_match("readme*", "readme.md"));
        assert!(glob_match("*.anim[1-9j]", "a.animj"));
        assert!(!glob_match("*.anim[1-9j]", "a.anim0"));
        assert!(glob_match("[!a]?c", "xbc"));
        assert!(!glob_match("[!a]?c", "abc"));
        assert!(glob_match("*a*b", "xxaxxab"));
        assert!(!glob_match("*.[1-9]", "a.10"));
    }

    /// A shell script without an extension was `application/octet-stream`, with no "Open with" entries.
    #[test]
    fn content_decides_when_the_name_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("deploy");
        std::fs::write(&script, "#!/bin/sh\necho hi\n").unwrap();
        let notes = dir.path().join("NOTES");
        std::fs::write(&notes, "plain words\n").unwrap();
        let binary = dir.path().join("blob");
        std::fs::write(&binary, [0u8, 1, 2, 3, 0xff]).unwrap();
        let mut db = MimeDb::default();
        let mut magic = Magic::default();
        let mut rules = b"MIME-Magic\0\n[50:application/x-shellscript]\n>0=\0\x02#!\n".to_vec();
        rules.extend(b"[50:application/pdf]\n>0=\0\x05%PDF-\n");
        magic.add(&rules);
        db.magic.set(magic).ok().unwrap();
        db.add_globs("50:text/plain:*.txt\n");
        assert_eq!(db.type_for_path(&script), "application/x-shellscript");
        assert_eq!(db.type_for_path(&notes), "text/plain");
        assert_eq!(db.type_for_path(&binary), UNKNOWN);
        assert_eq!(db.type_for_path(dir.path()), DIRECTORY);
    }

    /// "Open with" on a named pipe blocked its worker for good: the content of special files is never read.
    #[test]
    fn a_named_pipe_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let pipe = dir.path().join("pipe");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let db = MimeDb::default();
        db.magic.set(Magic::default()).ok().unwrap();
        assert_eq!(db.type_for_path(&pipe), "inode/fifo");
        // Also when the pipe takes a file's place after the check.
        assert_eq!(db.magic().type_of_file(&pipe), None);
    }

    #[test]
    fn comments() {
        let xml = r#"<mime-type type="text/x-rust"><comment>Rust source code</comment>
            <comment xml:lang="de">Rust-Quelltext</comment><comment xml:lang="fr">Code &amp; source</comment></mime-type>"#;
        assert_eq!(comment_from_xml(xml, &["de_DE".into(), "de".into()]).unwrap(), "Rust-Quelltext");
        assert_eq!(comment_from_xml(xml, &["fr".into()]).unwrap(), "Code & source");
        assert_eq!(comment_from_xml(xml, &[]).unwrap(), "Rust source code");
    }
}
