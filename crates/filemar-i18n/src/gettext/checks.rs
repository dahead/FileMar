//! The checks every catalog passes, at build time (the runtime's build script builds them in only when they pass)
//! and in the tool's `check`: the header, the plural forms and the placeholders, against English.

use super::po::Catalog;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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
pub(crate) fn read(path: &Path) -> Result<Catalog, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Catalog::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// What is wrong with catalog `c` of language `code`: header fields, plural forms, and placeholders that differ from
/// the text of the same id in `english` (the English catalog; for English itself, `c` again, which compares every
/// plural form with the first). `plural_forms` reads a `Plural-Forms` header into its number of forms (the plural
/// rules' parser, which the tool takes from the library and the build script includes by path).
pub(crate) fn problems(
    c: &Catalog,
    code: &str,
    english: &Catalog,
    plural_forms: impl Fn(&str) -> Result<usize, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    if c.field("Language") != Some(code) {
        out.push(format!("the header's Language is not {code}"));
    }
    let forms = match c.field("Plural-Forms").map(plural_forms) {
        Some(Ok(forms)) => forms,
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
