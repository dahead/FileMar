//! filemar's catalogs in the repository: the message ids of all crates under `crates/` go into the template
//! `crates/filemar-core/i18n/filemar.pot`; every `<code>.po` next to it holds one language with exactly the
//! template's ids. English (`en.po`) is a catalog like the others and the reference of every check: its texts
//! decide the placeholders, and a text missing in a language falls back to it.

use crate::extract::{Found, extract};
use crate::{Catalog, Entry, PluralRule, placeholders};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Folder of the core catalogs, relative to the repository root.
pub const CATALOGS: &str = "crates/filemar-core/i18n";
/// File name of the template.
pub(crate) const TEMPLATE: &str = "filemar.pot";
/// Language code of the English catalog.
pub const ENGLISH: &str = "en";
/// Language code of the German catalog, which the project keeps complete next to English.
pub const GERMAN: &str = "de";

/// Crates whose texts are not filemar's (the extractor itself).
const SKIPPED: &[&str] = &["filemar-i18n", "target"];

/// Every Rust file under `crates/` but build scripts, sorted.
pub(crate) fn source_files(root: &Path) -> Vec<PathBuf> {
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
            if !SKIPPED.contains(&name.as_str()) {
                collect(&path, out);
            }
        } else if name.ends_with(".rs") && name != "build.rs" {
            out.push(path);
        }
    }
}

/// One translation call in the source: what the extractor found and where (`crates/…/file.rs:line`).
pub struct Use {
    pub found: Found,
    pub at: String,
}

/// Every translation call in the source below `root`, in file order.
pub fn uses(root: &Path) -> Result<Vec<Use>, String> {
    let mut out = Vec::new();
    for file in source_files(root) {
        let source = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let shown = file.strip_prefix(root).unwrap_or(&file).display().to_string();
        for found in extract(&source).map_err(|e| format!("{shown}: {e}"))? {
            let at = format!("{shown}:{}", found.line);
            out.push(Use { found, at });
        }
    }
    Ok(out)
}

/// Whether `id` is a message id: lowercase words (`a-z`, digits, `_`) joined by dots, at least two (`area.name`).
pub(crate) fn valid_id(id: &str) -> bool {
    let word = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    id.contains('.') && id.split('.').all(word)
}

/// A message id of the template while it is collected: plural or not, comments and first place in the source.
struct Collected {
    plural: bool,
    comments: Vec<String>,
    first: String,
}

/// The template made from the source below `root`.
pub fn template(root: &Path) -> Result<Catalog, String> {
    template_of(&uses(root)?)
}

/// The template of the calls `uses`.
pub(crate) fn template_of(uses: &[Use]) -> Result<Catalog, String> {
    let mut ids: BTreeMap<&str, Collected> = BTreeMap::new();
    for Use { found, at } in uses {
        if !valid_id(&found.id) {
            return Err(format!("{at}: \"{}\" is not a message id (lowercase words with dots: area.name)", found.id));
        }
        let known = ids.entry(&found.id).or_insert_with(|| Collected {
            plural: found.plural,
            comments: Vec::new(),
            first: at.clone(),
        });
        if known.plural != found.plural {
            return Err(format!("\"{}\" is used with and without plural forms ({} and {at})", found.id, known.first));
        }
        if let Some(comment) = &found.comment
            && !known.comments.contains(comment)
        {
            known.comments.push(comment.clone());
        }
    }
    let mut catalog = Catalog {
        notes: vec![
            "Every message id of filemar, taken from the source by `cargo run -p filemar-i18n -- update`.".to_owned(),
            "A new language starts as a copy: `cargo run -p filemar-i18n -- new <code> <name> <plural forms>`."
                .to_owned(),
        ],
        header: Vec::new(),
        entries: Vec::with_capacity(ids.len()),
    };
    catalog.set_field("Project-Id-Version", "filemar");
    catalog.set_field("Content-Type", "text/plain; charset=UTF-8");
    catalog.set_field("Plural-Forms", "nplurals=2; plural=(n != 1);");
    for (id, Collected { plural, comments, .. }) in ids {
        let strings = vec![String::new(); if plural { 2 } else { 1 }];
        // A plural entry repeats its id as `msgid_plural`.
        let plural = plural.then(|| id.to_owned());
        catalog.entries.push(Entry { id: id.to_owned(), plural, strings, comments, ..Entry::default() });
    }
    Ok(catalog)
}

/// What is wrong with the calls `uses`: a `tf!` / `tn!` that fills another number of placeholders than its English
/// text has.
pub fn call_problems(uses: &[Use], english: &Catalog) -> Vec<String> {
    let texts = first_texts(english);
    let mut out = Vec::new();
    for Use { found, at } in uses {
        if let (Some(args), Some(text)) = (found.args, texts.get(found.id.as_str())) {
            let wanted = placeholders(text);
            if args != wanted {
                out.push(format!("{at}: \"{}\" gets {args} value(s), its English text has {wanted} {{}}", found.id));
            }
        }
    }
    out
}

/// Every id `uses` calls that has no English text in `english` (missing, empty or fuzzy): it would show as its raw
/// id. One line per id, at its first call.
pub fn missing_ids(uses: &[Use], english: &Catalog) -> Vec<String> {
    let texts: BTreeMap<&str, &Entry> = english.entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for Use { found, at } in uses {
        if !seen.insert(found.id.as_str()) {
            continue;
        }
        match texts.get(found.id.as_str()) {
            None => out.push(format!("{at}: \"{}\" is not in {ENGLISH}.po", found.id)),
            Some(e) if !e.translated() => {
                out.push(format!("{at}: \"{}\" has no English text in {ENGLISH}.po", found.id))
            }
            Some(_) => {}
        }
    }
    out
}

/// The ids of `english` that no call in `uses` names any more.
pub fn unused_ids<'a>(uses: &[Use], english: &'a Catalog) -> Vec<&'a str> {
    let used: std::collections::BTreeSet<&str> = uses.iter().map(|u| u.found.id.as_str()).collect();
    english.entries.iter().map(|e| e.id.as_str()).filter(|id| !used.contains(id)).collect()
}

/// The first non-empty text of every entry of `c`, by id.
fn first_texts(c: &Catalog) -> BTreeMap<&str, &str> {
    c.entries
        .iter()
        .filter_map(|e| Some((e.id.as_str(), e.strings.first().filter(|s| !s.is_empty())?.as_str())))
        .collect()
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

/// The template and every core catalog as their files should read after the calls `uses`: `(path, text)`.
pub fn wanted(root: &Path, uses: &[Use]) -> Result<Vec<(PathBuf, String)>, String> {
    let template = template_of(uses)?;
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

/// What is wrong with catalog `c` of language `code`: header fields, plural forms, and placeholders that differ from
/// the text of the same id in `english` (the English catalog; for English itself, `c` again, which compares every
/// plural form with the first).
pub fn problems(c: &Catalog, code: &str, english: &Catalog) -> Vec<String> {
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
    let reference = first_texts(english);
    for e in &c.entries {
        if e.plural.is_some() && e.strings.len() != forms {
            out.push(format!("\"{}\" has {} plural forms instead of {forms}", e.id, e.strings.len()));
        }
        let Some(wanted) = reference.get(e.id.as_str()).map(|s| placeholders(s)) else { continue };
        for s in e.strings.iter().filter(|s| !s.is_empty()) {
            if placeholders(s) != wanted {
                out.push(format!("{}: \"{s}\" has not the {wanted} placeholder(s) {{}} of the English text", e.id));
            }
        }
    }
    out
}

/// The English catalog of the repository.
pub fn english(root: &Path) -> Result<Catalog, String> {
    read(&root.join(CATALOGS).join(format!("{ENGLISH}.po")))
}

/// The ids of `english` that catalog `c` has no translated text for.
pub fn untranslated<'a>(c: &Catalog, english: &'a Catalog) -> Vec<&'a str> {
    let done: std::collections::HashSet<&str> =
        c.entries.iter().filter(|e| e.translated()).map(|e| e.id.as_str()).collect();
    english.entries.iter().map(|e| e.id.as_str()).filter(|id| !done.contains(id)).collect()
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
