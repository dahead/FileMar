//! The catalog files of a folder: one per language, named by its language code (`de.po`).

use super::po::{Catalog, SyntaxError};
use std::borrow::Cow;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The code of a catalog's language ("en", "de", "pt_BR"): its file's name and its header's `Language`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct LanguageCode(Cow<'static, str>);

impl LanguageCode {
    /// English: the reference of every check and the language a missing text falls back to.
    pub(crate) const ENGLISH: LanguageCode = LanguageCode::fixed("en");

    pub(crate) const fn fixed(code: &'static str) -> LanguageCode {
        LanguageCode(Cow::Borrowed(code))
    }

    pub(crate) fn new(code: &str) -> LanguageCode {
        LanguageCode(Cow::Owned(code.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// Name of the language's catalog file (`de.po`).
    pub(crate) fn file_name(&self) -> String {
        format!("{}.po", self.0)
    }
}

impl fmt::Display for LanguageCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The catalog file of a language.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CatalogFile {
    pub(crate) code: LanguageCode,
    pub(crate) path: PathBuf,
}

impl CatalogFile {
    /// The file of language `code` in folder `dir`.
    pub(crate) fn in_dir(dir: &Path, code: LanguageCode) -> CatalogFile {
        let path = dir.join(code.file_name());
        CatalogFile { code, path }
    }

    /// Reads and parses the catalog.
    pub(crate) fn read(&self) -> Result<Catalog, CatalogError> {
        let error = |kind| CatalogError { path: self.path.clone(), kind };
        let text = fs::read_to_string(&self.path).map_err(|e| error(CatalogErrorKind::Read(e)))?;
        Catalog::parse(&text).map_err(|e| error(CatalogErrorKind::Syntax(e)))
    }
}

/// The catalog files of `dir`, sorted by language code.
pub(crate) fn catalogs_in(dir: &Path) -> Vec<CatalogFile> {
    let mut out: Vec<CatalogFile> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "po"))
        .filter_map(|path| Some(CatalogFile { code: LanguageCode::new(path.file_stem()?.to_str()?), path }))
        .collect();
    out.sort();
    out
}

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
