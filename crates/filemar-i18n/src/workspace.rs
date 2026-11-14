//! filemar's catalogs in the repository: the texts of all crates under `crates/` go into the template
//! `crates/filemar-core/i18n/filemar.pot`; every `<code>.po` next to it holds one language with exactly the
//! template's texts. Plugins keep their own catalogs (`plugins/<name>/i18n/<code>.po`), which are only checked.

use crate::extract::{Found, extract};
use crate::{Catalog, Entry, PluralRule, placeholders};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Folder of the core catalogs, relative to the repository root.
pub const CATALOGS: &str = "crates/filemar-core/i18n";
/// File name of the template.
pub const TEMPLATE: &str = "filemar.pot";

/// Crates whose texts are not filemar's (the extractor itself; the test plugins of the plugin host and the
/// self-test).
const SKIPPED: &[&str] = &["filemar-i18n", "fault-plugin", "vfs-plugin", "target"];

/// Every Rust file under `crates/` that is not test code, sorted.
pub fn source_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect(&root.join("crates"), &mut out);
    out.sort();
    out
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !SKIPPED.contains(&name.as_str()) && name != "tests" && name != "benches" {
                collect(&path, out);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") && name != "build.rs" {
            out.push(path);
        }
    }
}

/// A text of the template while it is collected: its plural, comments and first place in the source.
struct Collected {
    plural: Option<String>,
    comments: Vec<String>,
    first: String,
}

/// The template made from the source below `root`.
pub fn template(root: &Path) -> Result<Catalog, String> {
    let mut texts: BTreeMap<(String, Option<String>), Collected> = BTreeMap::new();
    for file in source_files(root) {
        let source = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let shown = file.strip_prefix(root).unwrap_or(&file).display().to_string();
        for Found { context, id, plural, comment, line } in extract(&source).map_err(|e| format!("{shown}: {e}"))? {
            if id.is_empty() {
                continue;
            }
            let at = format!("{shown}:{line}");
            if let Some(p) = &plural
                && placeholders(p) != placeholders(&id)
            {
                // Some languages use the singular form for many counts, so it must show the count too.
                return Err(format!("{at}: \"{id}\" and \"{p}\" need the same placeholders"));
            }
            let known = texts.entry((id.clone(), context)).or_insert_with(|| Collected {
                plural: plural.clone(),
                comments: Vec::new(),
                first: at.clone(),
            });
            if known.plural != plural {
                return Err(format!("\"{id}\" is used with two different plurals ({} and {at})", known.first));
            }
            if let Some(comment) = comment
                && !known.comments.contains(&comment)
            {
                known.comments.push(comment);
            }
        }
    }
    let mut catalog = Catalog {
        notes: vec![
            "Every text of filemar, taken from the source by `cargo run -p filemar-i18n -- update`.".to_owned(),
            "A new language starts as a copy: `cargo run -p filemar-i18n -- new <code> <name> <plural forms>`."
                .to_owned(),
        ],
        header: Vec::new(),
        entries: Vec::with_capacity(texts.len()),
    };
    catalog.set_field("Project-Id-Version", "filemar");
    catalog.set_field("Content-Type", "text/plain; charset=UTF-8");
    catalog.set_field("Plural-Forms", "nplurals=2; plural=(n != 1);");
    for ((id, context), Collected { plural, comments, .. }) in texts {
        let strings = vec![String::new(); if plural.is_some() { 2 } else { 1 }];
        catalog.entries.push(Entry { context, id, plural, strings, comments, ..Entry::default() });
    }
    Ok(catalog)
}

/// `old` with exactly the template's texts: translations of texts still in the template are kept, texts the
/// template no longer has are dropped, new ones come in untranslated.
pub fn merge(template: &Catalog, old: &Catalog) -> Catalog {
    let forms = old.field("Plural-Forms").and_then(|f| PluralRule::parse(f).ok()).map_or(2, |r| r.count());
    let mut known: BTreeMap<(&str, Option<&str>), &Entry> = BTreeMap::new();
    for e in &old.entries {
        known.insert((&e.id, e.context.as_deref()), e);
    }
    let mut out = Catalog { notes: old.notes.clone(), header: old.header.clone(), entries: Vec::new() };
    for t in &template.entries {
        let size = if t.plural.is_some() { forms } else { 1 };
        let mut entry = Entry { strings: vec![String::new(); size], ..t.clone() };
        if let Some(e) =
            known.get(&(t.id.as_str(), t.context.as_deref())).filter(|e| e.plural.is_some() == t.plural.is_some())
        {
            entry.notes = e.notes.clone();
            entry.fuzzy = e.fuzzy;
            for (to, from) in entry.strings.iter_mut().zip(&e.strings) {
                to.clone_from(from);
            }
        }
        out.entries.push(entry);
    }
    out
}

/// The core catalogs (`<code>.po`) with their language codes, sorted by code.
pub fn languages(root: &Path) -> Vec<(String, PathBuf)> {
    catalogs_in(&root.join(CATALOGS))
}

/// The `<code>.po` files of `dir`, sorted by code.
pub fn catalogs_in(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "po"))
        .filter_map(|p| Some((p.file_stem()?.to_str()?.to_owned(), p)))
        .collect();
    out.sort();
    out
}

/// The template and every core catalog as their files should read: `(path, text)`.
pub fn wanted(root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let template = template(root)?;
    let mut out = vec![(root.join(CATALOGS).join(TEMPLATE), template.write())];
    for (_, path) in languages(root) {
        let old = read(&path)?;
        out.push((path, merge(&template, &old).write()));
    }
    Ok(out)
}

/// Reads and parses a catalog.
pub fn read(path: &Path) -> Result<Catalog, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Catalog::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// What is wrong with catalog `c` of language `code`: header fields, plural forms, placeholders. (filemar's own
/// catalogs also need `X-Native-Name`, the language's name in itself; plugin catalogs do not.)
pub fn problems(c: &Catalog, code: &str) -> Vec<String> {
    let mut out = Vec::new();
    if c.field("Language") != Some(code) {
        out.push(format!("the header's Language is not {code}"));
    }
    let forms = match c.field("Plural-Forms").map(PluralRule::parse) {
        Some(Ok(rule)) => rule.count(),
        Some(Err(e)) => {
            out.push(format!("Plural-Forms: {e}"));
            2
        }
        None => {
            out.push("the header has no Plural-Forms".to_owned());
            2
        }
    };
    for e in &c.entries {
        if e.plural.is_some() && e.strings.len() != forms {
            out.push(format!("\"{}\" has {} plural forms instead of {forms}", e.id, e.strings.len()));
        }
        let wanted = placeholders(e.plural.as_deref().unwrap_or(&e.id));
        for s in e.strings.iter().filter(|s| !s.is_empty()) {
            if placeholders(s) != wanted {
                out.push(format!("\"{s}\" has not the {wanted} placeholder(s) {{}} of \"{}\"", e.id));
            }
        }
    }
    out
}

/// Number of translated entries and of all entries.
pub fn progress(c: &Catalog) -> (usize, usize) {
    (c.entries.iter().filter(|e| e.translated()).count(), c.entries.len())
}

/// The root of the repository this crate was built in.
pub fn repo_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap_or(root)
}
