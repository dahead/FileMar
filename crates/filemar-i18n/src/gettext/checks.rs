//! The checks every catalog passes, at build time (the runtime's build script builds them in only when they pass)
//! and in the tool's `check`: the header, the plural forms and the placeholders, against English. The plural rules
//! are the crate root's `PluralRule`: the tool takes it from the library, the build script includes it by path.

use super::files::LanguageCode;
use super::header::HeaderField;
use super::id::MessageId;
use super::po::{Catalog, Texts};
use crate::{PluralRule, PluralRuleError};
use std::collections::BTreeMap;
use std::fmt;

/// What is wrong with a catalog (see [`problems`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CatalogProblem {
    /// The header's `Language` is not the catalog's language code.
    WrongLanguage {
        code: LanguageCode,
    },
    BadPluralForms(PluralRuleError),
    NoPluralForms,
    /// A plural entry has `found` forms, the language `wanted`.
    PluralCount {
        id: MessageId,
        found: usize,
        wanted: usize,
    },
    /// A text has another number of placeholders than the English text of its id (`wanted`).
    Placeholders {
        id: MessageId,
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

/// The first text of every entry of `c` that has one, by id.
pub(crate) fn first_texts(c: &Catalog) -> BTreeMap<&MessageId, &str> {
    c.entries.iter().filter_map(|e| Some((&e.id, e.texts.first()?))).collect()
}

impl Catalog {
    /// The plural rule the header gives (`None` without `Plural-Forms`).
    pub(crate) fn plural_rule(&self) -> Option<Result<PluralRule, PluralRuleError>> {
        self.header.get(HeaderField::PluralForms).map(PluralRule::parse)
    }
}

/// What is wrong with catalog `c` of language `code`: header fields, plural forms, and placeholders that differ from
/// the text of the same id in `english` (the English catalog; for English itself, `c` again, which compares every
/// plural form with the first).
pub(crate) fn problems(c: &Catalog, code: &LanguageCode, english: &Catalog) -> Vec<CatalogProblem> {
    let mut out = Vec::new();
    if c.header.get(HeaderField::Language) != Some(code.as_str()) {
        out.push(CatalogProblem::WrongLanguage { code: code.clone() });
    }
    let forms = match c.plural_rule() {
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
        if let Texts::Plural { forms: found, .. } = &e.texts
            && found.len() != forms
        {
            out.push(CatalogProblem::PluralCount { id: e.id.clone(), found: found.len(), wanted: forms });
        }
        let Some(wanted) = reference.get(&e.id).map(|s| placeholders(s)) else { continue };
        for s in e.texts.strings().iter().filter(|s| !s.is_empty()) {
            if placeholders(s) != wanted {
                out.push(CatalogProblem::Placeholders { id: e.id.clone(), text: s.clone(), wanted });
            }
        }
    }
    out
}
