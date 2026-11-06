//! MIME types from the shared-mime-info database: extension -> type (`mime/globs2`), type -> icon name
//! (`mime/generic-icons`, `mime/icons`), parent types (`mime/subclasses`) and type descriptions (`mime/<type>.xml`).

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

    /// `weight:type:glob[:flags]` lines; only simple `*.ext` globs are used.
    pub fn add_globs(&mut self, text: &str) {
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = line.split(':');
            let (Some(weight), Some(mime), Some(glob)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let Some(ext) = glob.strip_prefix("*.") else { continue };
            if ext.contains(['*', '?', '[']) {
                continue;
            }
            let weight = weight.parse().unwrap_or(50);
            let entry = self.by_ext.entry(ext.to_lowercase()).or_insert((0, String::new()));
            if weight >= entry.0 {
                *entry = (weight, mime.to_owned());
            }
        }
    }

    /// Type of a file name by its extension; the longest matching extension wins ("a.tar.gz" -> tar.gz).
    pub fn type_for_name(&self, name: &str) -> &str {
        let lower = name.to_lowercase();
        let mut rest = lower.as_str();
        while let Some(dot) = rest.find('.') {
            rest = &rest[dot + 1..];
            if let Some((_, mime)) = self.by_ext.get(rest) {
                return mime;
            }
        }
        UNKNOWN
    }

    pub fn type_for_path(&self, path: &Path) -> &str {
        if path.is_dir() {
            return DIRECTORY;
        }
        path.file_name().map_or(UNKNOWN, |n| self.type_for_name(&n.to_string_lossy()))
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
        assert_eq!(db.type_for_name("README"), UNKNOWN);
        assert_eq!(db.type_for_ext("gz"), "application/gzip");
        assert_eq!(db.icon_names("text/plain")[0], "text-plain");
        assert_eq!(db.parents("text/x-rust"), vec!["text/plain"]);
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
