//! What the tool finds wrong, one variant per kind, worded by `Display` where it is printed: problems that fail
//! `check`, warnings that only tell, and the errors that stop a command.

use super::extract::UnterminatedString;
use super::workspace::GERMAN;
use crate::gettext::{CatalogError, CatalogProblem, ENGLISH};
use filemar_i18n::PluralRuleError;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// What shows a raw id or a wrong text at run time: `check` fails on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    /// A call at `at` uses `id`, which is not in the English catalog.
    MissingId { at: String, id: String },
    /// A call at `at` uses `id`, whose English text is empty or fuzzy.
    UntranslatedEnglish { at: String, id: String },
    /// A `tf!` / `tn!` at `at` fills `args` values into the text of `id`, which has `wanted` placeholders.
    CallArguments { at: String, id: String, args: usize, wanted: usize },
    /// What is wrong with the catalog of language `code`.
    Catalog { code: String, problem: CatalogProblem },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::MissingId { at, id } => write!(f, "{at}: \"{id}\" is not in {ENGLISH}.po"),
            Problem::UntranslatedEnglish { at, id } => write!(f, "{at}: \"{id}\" has no English text in {ENGLISH}.po"),
            Problem::CallArguments { at, id, args, wanted } => {
                write!(f, "{at}: \"{id}\" gets {args} value(s), its English text has {wanted} {{}}")
            }
            Problem::Catalog { code, problem } => write!(f, "{code}.po: {problem}"),
        }
    }
}

/// A leftover that costs nothing at run time; `update` removes or rewrites it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Warning {
    /// An id of the English catalog that no code uses.
    UnusedId(String),
    /// An id without a text in the German catalog, which the project keeps complete.
    NoGermanText(String),
    /// A catalog file (relative to the repository) that `update` would rewrite.
    OutOfDate(PathBuf),
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::UnusedId(id) => write!(f, "\"{id}\" is in {ENGLISH}.po but no code uses it"),
            Warning::NoGermanText(id) => write!(f, "\"{id}\" has no German text in {GERMAN}.po"),
            Warning::OutOfDate(path) => write!(f, "{} is out of date", path.display()),
        }
    }
}

/// Why a command stopped.
#[derive(Debug)]
pub(crate) enum ToolError {
    Usage,
    Catalog(CatalogError),
    /// A source file (relative to the repository) cannot be read.
    Source {
        file: PathBuf,
        error: io::Error,
    },
    /// A source file (relative to the repository) that the extractor cannot read on.
    Extract {
        file: PathBuf,
        error: UnterminatedString,
    },
    /// A call at `at` names `id`, which is no message id.
    NotAnId {
        at: String,
        id: String,
    },
    /// `id` is used with plural forms at one place and without at the other.
    PluralMismatch {
        id: String,
        first: String,
        at: String,
    },
    Write {
        path: PathBuf,
        error: io::Error,
    },
    /// The catalog of a new language exists already.
    Exists(PathBuf),
    PluralRule(PluralRuleError),
    /// `check` found problems.
    Failed(Vec<Problem>),
}

impl From<CatalogError> for ToolError {
    fn from(e: CatalogError) -> Self {
        ToolError::Catalog(e)
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolError::Usage => {
                f.write_str("usage: filemar-i18n update | check | status | new <code> <native name> <plural forms>")
            }
            ToolError::Catalog(e) => e.fmt(f),
            ToolError::Source { file, error } => write!(f, "{}: {error}", file.display()),
            ToolError::Extract { file, error } => write!(f, "{}: {error}", file.display()),
            ToolError::NotAnId { at, id } => {
                write!(f, "{at}: \"{id}\" is not a message id (lowercase words with dots: area.name)")
            }
            ToolError::PluralMismatch { id, first, at } => {
                write!(f, "\"{id}\" is used with and without plural forms ({first} and {at})")
            }
            ToolError::Write { path, error } => write!(f, "{}: {error}", path.display()),
            ToolError::Exists(path) => write!(f, "{} exists already", path.display()),
            ToolError::PluralRule(e) => e.fmt(f),
            ToolError::Failed(problems) => {
                for problem in problems {
                    writeln!(f, "{problem}")?;
                }
                f.write_str("run `cargo run -p filemar-i18n -- update` and give the new ids their texts")
            }
        }
    }
}
