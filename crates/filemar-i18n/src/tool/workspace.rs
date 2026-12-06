//! filemar's catalogs in the repository: the message ids of all the workspace's crates go into the template; every
//! catalog next to it holds one language with exactly the template's ids. English is a catalog like the others and
//! the reference of every check: its texts decide the placeholders, and a text missing in a language falls back to
//! it.

use super::extract::{Found, extract};
use super::problem::{Problem, ToolError};
use crate::gettext::{Catalog, CatalogError, ENGLISH, Entry, catalogs_in, first_texts, placeholders, read};
use filemar_i18n::PluralRule;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Folder of the catalogs, relative to the repository root.
pub(crate) const CATALOGS: &str = "crates/filemar-i18n/i18n";
/// File name of the template.
pub(crate) const TEMPLATE: &str = "filemar.pot";
/// Language code of the German catalog, which the project keeps complete next to English.
pub(crate) const GERMAN: &str = "de";

/// Folders whose texts are not filemar's (the extractor and the catalog model of the tool, build output), relative
/// to the repository root; the translation runtime of this crate is read like every crate.
const SKIPPED: &[&str] = &["crates/filemar-i18n/src/tool", "crates/filemar-i18n/src/gettext"];

/// Every Rust file of the workspace's crates but build scripts, sorted.
pub(crate) fn source_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect(root, &root.join("crates"), &mut out);
    out.sort();
    out
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            let skipped =
                name == "target" || SKIPPED.iter().any(|s| path.strip_prefix(root).is_ok_and(|p| p == Path::new(s)));
            if !skipped {
                collect(root, &path, out);
            }
        } else if name.ends_with(".rs") && name != "build.rs" {
            out.push(path);
        }
    }
}

/// One translation call in the source: what the extractor found and where (`crates/…/file.rs:line`).
pub(crate) struct Use {
    pub(crate) found: Found,
    pub(crate) at: String,
}

/// Every translation call in the source below `root`, in file order.
pub(crate) fn uses(root: &Path) -> Result<Vec<Use>, ToolError> {
    let mut out = Vec::new();
    for file in source_files(root) {
        let shown = file.strip_prefix(root).unwrap_or(&file).to_path_buf();
        let source = fs::read_to_string(&file).map_err(|error| ToolError::Source { file: shown.clone(), error })?;
        let found = extract(&source).map_err(|error| ToolError::Extract { file: shown.clone(), error })?;
        for found in found {
            let at = format!("{}:{}", shown.display(), found.line);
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

/// The template of the calls `uses`.
pub(crate) fn template_of(uses: &[Use]) -> Result<Catalog, ToolError> {
    let mut ids: BTreeMap<&str, Collected> = BTreeMap::new();
    for Use { found, at } in uses {
        if !valid_id(&found.id) {
            return Err(ToolError::NotAnId { at: at.clone(), id: found.id.clone() });
        }
        let known = ids.entry(&found.id).or_insert_with(|| Collected {
            plural: found.plural,
            comments: Vec::new(),
            first: at.clone(),
        });
        if known.plural != found.plural {
            let (id, first, at) = (found.id.clone(), known.first.clone(), at.clone());
            return Err(ToolError::PluralMismatch { id, first, at });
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
pub(crate) fn call_problems(uses: &[Use], english: &Catalog) -> Vec<Problem> {
    let texts = first_texts(english);
    let mut out = Vec::new();
    for Use { found, at } in uses {
        if let (Some(args), Some(text)) = (found.args, texts.get(found.id.as_str())) {
            let wanted = placeholders(text);
            if args != wanted {
                out.push(Problem::CallArguments { at: at.clone(), id: found.id.clone(), args, wanted });
            }
        }
    }
    out
}

/// Every id `uses` calls that has no English text in `english` (missing, empty or fuzzy): it would show as its raw
/// id. One line per id, at its first call.
pub(crate) fn missing_ids(uses: &[Use], english: &Catalog) -> Vec<Problem> {
    let texts: BTreeMap<&str, &Entry> = english.entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for Use { found, at } in uses {
        if !seen.insert(found.id.as_str()) {
            continue;
        }
        let (at, id) = (at.clone(), found.id.clone());
        match texts.get(found.id.as_str()) {
            None => out.push(Problem::MissingId { at, id }),
            Some(e) if !e.translated() => out.push(Problem::UntranslatedEnglish { at, id }),
            Some(_) => {}
        }
    }
    out
}

/// The ids of `english` that no call in `uses` names any more.
pub(crate) fn unused_ids<'a>(uses: &[Use], english: &'a Catalog) -> Vec<&'a str> {
    let used: std::collections::BTreeSet<&str> = uses.iter().map(|u| u.found.id.as_str()).collect();
    english.entries.iter().map(|e| e.id.as_str()).filter(|id| !used.contains(id)).collect()
}

/// `old` with exactly the template's texts: translations of texts still in the template are kept, texts the
/// template no longer has are dropped, new ones come in untranslated.
pub(crate) fn merge(template: &Catalog, old: &Catalog) -> Catalog {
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

/// The catalogs with their language codes, sorted by code.
pub(crate) fn languages(root: &Path) -> Vec<(String, PathBuf)> {
    catalogs_in(&root.join(CATALOGS))
}

/// The template and every catalog as their files should read after the calls `uses`: `(path, text)`.
pub(crate) fn wanted(root: &Path, uses: &[Use]) -> Result<Vec<(PathBuf, String)>, ToolError> {
    let template = template_of(uses)?;
    let mut out = vec![(root.join(CATALOGS).join(TEMPLATE), template.write())];
    for (_, path) in languages(root) {
        let old = read(&path)?;
        out.push((path, merge(&template, &old).write()));
    }
    Ok(out)
}

/// The English catalog of the repository.
pub(crate) fn english(root: &Path) -> Result<Catalog, CatalogError> {
    read(&root.join(CATALOGS).join(format!("{ENGLISH}.po")))
}

/// The ids of `english` that catalog `c` has no translated text for.
pub(crate) fn untranslated<'a>(c: &Catalog, english: &'a Catalog) -> Vec<&'a str> {
    let done: std::collections::HashSet<&str> =
        c.entries.iter().filter(|e| e.translated()).map(|e| e.id.as_str()).collect();
    english.entries.iter().map(|e| e.id.as_str()).filter(|id| !done.contains(id)).collect()
}

/// Number of translated entries and of all entries.
pub(crate) fn progress(c: &Catalog) -> (usize, usize) {
    (c.entries.iter().filter(|e| e.translated()).count(), c.entries.len())
}

/// The root of the repository this crate was built in.
pub(crate) fn repo_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap_or(root)
}
