//! filemar's translations in gettext form. Every language is a catalog (`<code>.po`): the US English text is the key
//! (`msgid`), the language's text is the value (`msgstr`); plural texts have one value per plural form of the
//! language (`Plural-Forms` in the catalog's header). `filemar.pot` is the template of all texts, extracted from the
//! source by [`extract`]; [`workspace`] keeps the template and the catalogs in step with the code.

pub mod extract;
pub mod plural;
pub mod po;
pub mod workspace;

pub use plural::PluralRule;
pub use po::{Catalog, Entry};

/// Number of `{}` placeholders in a text (`{{` and `}}` are escaped braces, not placeholders).
pub fn placeholders(text: &str) -> usize {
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

#[cfg(test)]
mod tests {
    #[test]
    fn placeholders_skip_escaped_braces() {
        assert_eq!(super::placeholders("{} of {} items {{x}}"), 2);
        assert_eq!(super::placeholders("none"), 0);
    }
}
