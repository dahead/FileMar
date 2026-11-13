//! One language's catalog in memory: the translated texts by their English key, its plural rule and number marks.

use filemar_i18n::{Catalog, PluralRule};
use std::collections::HashMap;

pub(super) struct Table {
    /// English text → translations (one, or one per plural form). Untranslated and fuzzy texts are left out, so
    /// they fall back to English; texts with a context are not used by filemar.
    texts: HashMap<Box<str>, Box<[Box<str>]>>,
    rule: PluralRule,
    separator: Box<str>,
    decimal: char,
}

/// The number whose translation gives the language's thousands separator and decimal mark.
// TRANSLATORS: the number 1234.5 written with your language's thousands separator and decimal mark (German: 1.234,5).
const NUMBER: &str = crate::tr_mark!("1,234.5");

impl Table {
    /// The catalog `source` (checked by the build script, so it parses).
    pub(super) fn new(source: &str) -> Table {
        let catalog = Catalog::parse(source).unwrap_or_default();
        let rule =
            catalog.field("Plural-Forms").and_then(|f| PluralRule::parse(f).ok()).unwrap_or_else(PluralRule::english);
        let texts: HashMap<Box<str>, Box<[Box<str>]>> = catalog
            .entries
            .into_iter()
            .filter(|e| e.context.is_none() && e.translated())
            .map(|e| (e.id.into_boxed_str(), e.strings.into_iter().map(String::into_boxed_str).collect()))
            .collect();
        let (separator, decimal) = texts.get(NUMBER).map_or((",", '.'), |s| number_marks(&s[0]));
        Table { separator: separator.into(), decimal, texts, rule }
    }

    pub(super) fn text(&'static self, text: &str) -> Option<&'static str> {
        self.texts.get(text).map(|s| &*s[0])
    }

    pub(super) fn plural(&'static self, singular: &str, n: u64) -> Option<&'static str> {
        let forms = self.texts.get(singular)?;
        forms.get(self.rule.index(n)).or(forms.first()).map(|s| &**s)
    }

    pub(super) fn number_marks(&'static self) -> (&'static str, char) {
        (&self.separator, self.decimal)
    }
}

/// Thousands separator and decimal mark from the translation of "1,234.5" ("1.234,5", "1 234,5", "1234,5").
fn number_marks(number: &str) -> (&str, char) {
    let mut chars = number.trim().chars();
    let (Some('5'), Some(decimal), Some('4')) = (chars.next_back(), chars.next_back(), chars.next_back()) else {
        return (",", '.');
    };
    let rest = chars.as_str();
    (rest.strip_prefix('1').and_then(|s| s.strip_suffix("23")).unwrap_or(","), decimal)
}

#[cfg(test)]
mod tests {
    use super::number_marks;

    #[test]
    fn number_marks_from_the_translated_number() {
        assert_eq!(number_marks("1,234.5"), (",", '.'));
        assert_eq!(number_marks("1.234,5"), (".", ','));
        assert_eq!(number_marks("1\u{202f}234,5"), ("\u{202f}", ','));
        assert_eq!(number_marks("1234,5"), ("", ','));
        assert_eq!(number_marks("nonsense"), (",", '.'));
    }
}
