//! The checks every catalog passes, at build time (the runtime's build script builds them in only when they pass)
//! and in the tool's `check`: the header, the plural forms and the placeholders, against English. The plural rules
//! are the crate root's `PluralRule`: the tool takes it from the library, the build script includes it by path.

use super::po::{Catalog, SyntaxError};
use crate::{PluralRule, PluralRuleError};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A catalog file that cannot be read.
#[derive(Debug)]
pub(crate) struct CatalogError {
    pub(crate) path: PathBuf,
    pub(crate) kind: CatalogErrorKind,
}

#[derive(Debug)]
pub(crate) enum CatalogErrorKind {
    Read(io::Error),
    Syntax(SyntaxError),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            CatalogErrorKind::Read(e) => write!(f, "{}: {e}", self.path.display()),
            CatalogErrorKind::Syntax(e) => write!(f, "{}: {e}", self.path.display()),
        }
    }
}

impl std::error::Error for CatalogError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            CatalogErrorKind::Read(e) => Some(e),
            CatalogErrorKind::Syntax(e) => Some(e),
        }
    }
}

/// What is wrong with a catalog (see [`problems`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CatalogProblem {
    /// The header's `Language` is not the catalog's language code.
    WrongLanguage {
        code: String,
    },
    BadPluralForms(PluralRuleError),
    NoPluralForms,
    /// A plural entry has `found` forms, the language `wanted`.
    PluralCount {
        id: String,
        found: usize,
        wanted: usize,
    },
    /// A text has another number of placeholders than the English text of its id (`wanted`).
    Placeholders {
        id: String,
        text: String,
        wanted: usize,
    },
}

impl fmt::Display for CatalogProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatalogProblem::WrongLanguage { code } => write!(f, "the header's Language is not {code}"),
            CatalogProblem::BadPluralForms(e) => write!(f, "Plural-Forms: {e}"),
            CatalogProblem::NoPluralForms => f.write_str("the header has no Plural-Forms"),
            CatalogProblem::PluralCount { id, found, wanted } => {
                write!(f, "\"{id}\" has {found} plural forms instead of {wanted}")
            }
            CatalogProblem::Placeholders { id, text, wanted } => {
                write!(f, "{id}: \"{text}\" has not the {wanted} placeholder(s) {{}} of the English text")
            }
        }
    }
}

/// Language code of the English catalog.
pub(crate) const ENGLISH: &str = "en";

/// Number of `{}` placeholders in a text (`{{` and `}}` are escaped braces, not placeholders).
pub(crate) fn placeholders(text: &str) -> usize {
    let mut count = 0;
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        let tail = &rest[i..];
        if let Some(after) = tail.strip_prefix("{}") {
            count += 1;
            rest = after;
        } else if let Some(after) = tail.strip_prefix("{{").or_else(|| tail.strip_prefix("}}")) {
            rest = after;
        } else {
            rest = &tail[1..];
        }
    }
    count
}

/// The first non-empty text of every entry of `c`, by id.
pub(crate) fn first_texts(c: &Catalog) -> BTreeMap<&str, &str> {
    c.entries
        .iter()
        .filter_map(|e| Some((e.id.as_str(), e.strings.first().filter(|s| !s.is_empty())?.as_str())))
        .collect()
}

/// The catalog files of `dir` with their language codes, sorted by code.
pub(crate) fn catalogs_in(dir: &Path) -> Vec<(String, PathBuf)> {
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

/// Reads and parses a catalog.
pub(crate) fn read(path: &Path) -> Result<Catalog, CatalogError> {
    let error = |kind| CatalogError { path: path.to_path_buf(), kind };
    let text = fs::read_to_string(path).map_err(|e| error(CatalogErrorKind::Read(e)))?;
    Catalog::parse(&text).map_err(|e| error(CatalogErrorKind::Syntax(e)))
}

/// What is wrong with catalog `c` of language `code`: header fields, plural forms, and placeholders that differ from
/// the text of the same id in `english` (the English catalog; for English itself, `c` again, which compares every
/// plural form with the first).
pub(crate) fn problems(c: &Catalog, code: &str, english: &Catalog) -> Vec<CatalogProblem> {
    let mut out = Vec::new();
    if c.field("Language") != Some(code) {
        out.push(CatalogProblem::WrongLanguage { code: code.to_owned() });
    }
    let forms = match c.field("Plural-Forms").map(PluralRule::parse) {
        Some(Ok(rule)) => rule.count(),
        Some(Err(e)) => {
            out.push(CatalogProblem::BadPluralForms(e));
            2
        }
        None => {
            out.push(CatalogProblem::NoPluralForms);
            2
        }
    };
    let reference = first_texts(english);
    for e in &c.entries {
        if e.plural.is_some() && e.strings.len() != forms {
            out.push(CatalogProblem::PluralCount { id: e.id.clone(), found: e.strings.len(), wanted: forms });
        }
        let Some(wanted) = reference.get(e.id.as_str()).map(|s| placeholders(s)) else { continue };
        for s in e.strings.iter().filter(|s| !s.is_empty()) {
            if placeholders(s) != wanted {
                out.push(CatalogProblem::Placeholders { id: e.id.clone(), text: s.clone(), wanted });
            }
        }
    }
    out
}
