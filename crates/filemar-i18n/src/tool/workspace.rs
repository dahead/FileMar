//! filemar's catalogs in the repository: the message ids of all the workspace's crates go into the template; every
//! catalog next to it holds one language with exactly the template's ids. English is a catalog like the others and
//! the reference of every check: its texts decide the placeholders, and a text missing in a language falls back to
//! it.

use super::extract::{CallKind, ExtractError, Found, extract};
use super::problem::{Problem, ToolError};
use crate::gettext::{
    Catalog, CatalogError, CatalogFile, Entry, HeaderField, LanguageCode, MessageId, Texts, catalogs_in, first_texts,
    placeholders,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Folder of the catalogs, relative to the repository root.
pub(crate) const CATALOGS: &str = "crates/filemar-i18n/i18n";
/// File name of the template.
pub(crate) const TEMPLATE: &str = "filemar.pot";
/// The German catalog's language, which the project keeps complete next to English.
pub(crate) const GERMAN: LanguageCode = LanguageCode::fixed("de");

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

/// A place in the source: the file (relative to the repository) and the 1-based line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SourcePos {
    pub(crate) file: PathBuf,
    pub(crate) line: usize,
}

impl fmt::Display for SourcePos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.file.display(), self.line)
    }
}

/// One translation call in the source.
pub(crate) struct Use {
    pub(crate) id: MessageId,
    pub(crate) kind: CallKind,
    /// The `TRANSLATORS:` comment next to the call.
    pub(crate) comment: Option<String>,
    pub(crate) at: SourcePos,
}

/// Every translation call in the source below `root`, in file order.
pub(crate) fn uses(root: &Path) -> Result<Vec<Use>, ToolError> {
    let mut out = Vec::new();
    for path in source_files(root) {
        let file = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let at = |line| SourcePos { file: file.clone(), line };
        let source = fs::read_to_string(&path).map_err(|error| ToolError::Source { file: file.clone(), error })?;
        let found =
            extract(&source).map_err(|ExtractError { line, kind }| ToolError::Extract { at: at(line), kind })?;
        out.extend(found.into_iter().map(|Found { id, kind, comment, line }| Use { id, kind, comment, at: at(line) }));
    }
    Ok(out)
}

/// A message id of the template while it is collected: plural or not, comments and first place in the source.
struct Collected<'a> {
    plural: bool,
    comments: Vec<String>,
    first: &'a SourcePos,
}

/// The template of the calls `uses`.
pub(crate) fn template_of(uses: &[Use]) -> Result<Catalog, ToolError> {
    let mut ids: BTreeMap<&MessageId, Collected<'_>> = BTreeMap::new();
    for Use { id, kind, comment, at } in uses {
        let plural = kind.is_plural();
        let known = ids.entry(id).or_insert_with(|| Collected { plural, comments: Vec::new(), first: at });
        if known.plural != plural {
            return Err(ToolError::PluralMismatch { id: id.clone(), first: known.first.clone(), at: at.clone() });
        }
        if let Some(comment) = comment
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
        ..Catalog::default()
    };
    catalog.header.set(HeaderField::ProjectIdVersion, "filemar");
    catalog.header.set(HeaderField::ContentType, "text/plain; charset=UTF-8");
    catalog.header.set(HeaderField::PluralForms, "nplurals=2; plural=(n != 1);");
    for (id, Collected { plural, comments, .. }) in ids {
        let texts = if plural { Texts::plural_of(id, 2) } else { Texts::Single(String::new()) };
        catalog.entries.push(Entry { context: None, id: id.clone(), texts, notes: Vec::new(), comments, fuzzy: false });
    }
    Ok(catalog)
}

/// What is wrong with the calls `uses`: a `tf!` / `tn!` that fills another number of placeholders than its English
/// text has.
pub(crate) fn call_problems(uses: &[Use], english: &Catalog) -> Vec<Problem> {
    let texts = first_texts(english);
    let mut out = Vec::new();
    for Use { id, kind, at, .. } in uses {
        if let (Some(args), Some(text)) = (kind.filled(), texts.get(id)) {
            let wanted = placeholders(text);
            if args != wanted {
                out.push(Problem::CallArguments { at: at.clone(), id: id.clone(), args, wanted });
            }
        }
    }
    out
}

/// Every id `uses` calls that has no English text in `english` (missing, empty or fuzzy): it would show as its raw
/// id. One line per id, at its first call.
pub(crate) fn missing_ids(uses: &[Use], english: &Catalog) -> Vec<Problem> {
    let texts: BTreeMap<&MessageId, &Entry> = english.entries.iter().map(|e| (&e.id, e)).collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for Use { id, at, .. } in uses {
        if !seen.insert(id) {
            continue;
        }
        let (at, id) = (at.clone(), id.clone());
        match texts.get(&id) {
            None => out.push(Problem::MissingId { at, id }),
            Some(e) if !e.translated() => out.push(Problem::UntranslatedEnglish { at, id }),
            Some(_) => {}
        }
    }
    out
}

/// The ids of `english` that no call in `uses` names any more.
pub(crate) fn unused_ids<'a>(uses: &[Use], english: &'a Catalog) -> Vec<&'a MessageId> {
    let used: BTreeSet<&MessageId> = uses.iter().map(|u| &u.id).collect();
    english.entries.iter().map(|e| &e.id).filter(|id| !used.contains(id)).collect()
}

/// `old` with exactly the template's texts: translations of texts still in the template are kept, texts the
/// template no longer has are dropped, new ones come in untranslated.
pub(crate) fn merge(template: &Catalog, old: &Catalog) -> Catalog {
    let forms = old.plural_rule().and_then(Result::ok).map_or(2, |rule| rule.count());
    let mut known: BTreeMap<(&MessageId, Option<&str>), &Entry> = BTreeMap::new();
    for e in &old.entries {
        known.insert((&e.id, e.context.as_deref()), e);
    }
    let mut out = Catalog { notes: old.notes.clone(), header: old.header.clone(), entries: Vec::new() };
    for t in &template.entries {
        let mut entry = Entry { texts: t.texts.blank(forms), ..t.clone() };
        if let Some(e) =
            known.get(&(&t.id, t.context.as_deref())).filter(|e| e.texts.is_plural() == t.texts.is_plural())
        {
            entry.notes.clone_from(&e.notes);
            entry.fuzzy = e.fuzzy;
            entry.texts.fill_from(&e.texts);
        }
        out.entries.push(entry);
    }
    out
}

/// The catalog files of the repository, sorted by language code.
pub(crate) fn languages(root: &Path) -> Vec<CatalogFile> {
    catalogs_in(&root.join(CATALOGS))
}

/// A catalog file as it should read.
pub(crate) struct CatalogText {
    pub(crate) path: PathBuf,
    pub(crate) text: String,
}

impl CatalogText {
    /// Whether the file reads like this already.
    pub(crate) fn is_written(&self) -> bool {
        fs::read_to_string(&self.path).ok().as_deref() == Some(self.text.as_str())
    }
}

/// The template and every catalog as their files should read after the calls `uses`.
pub(crate) fn wanted(root: &Path, uses: &[Use]) -> Result<Vec<CatalogText>, ToolError> {
    let template = template_of(uses)?;
    let mut out = vec![CatalogText { path: root.join(CATALOGS).join(TEMPLATE), text: template.write() }];
    for file in languages(root) {
        let text = merge(&template, &file.read()?).write();
        out.push(CatalogText { path: file.path, text });
    }
    Ok(out)
}

/// The catalog of language `code` in the repository.
pub(crate) fn catalog(root: &Path, code: LanguageCode) -> Result<Catalog, CatalogError> {
    CatalogFile::in_dir(&root.join(CATALOGS), code).read()
}

/// The ids of `english` that catalog `c` has no translated text for.
pub(crate) fn untranslated<'a>(c: &Catalog, english: &'a Catalog) -> Vec<&'a MessageId> {
    let done: BTreeSet<&MessageId> = c.entries.iter().filter(|e| e.translated()).map(|e| &e.id).collect();
    english.entries.iter().map(|e| &e.id).filter(|id| !done.contains(id)).collect()
}

/// How far a catalog is translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Progress {
    /// Translated entries.
    pub(crate) done: usize,
    /// All entries.
    pub(crate) all: usize,
}

impl Progress {
    pub(crate) fn of(c: &Catalog) -> Progress {
        Progress { done: c.entries.iter().filter(|e| e.translated()).count(), all: c.entries.len() }
    }
}

/// The root of the repository this crate was built in.
pub(crate) fn repo_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap_or(root)
}
