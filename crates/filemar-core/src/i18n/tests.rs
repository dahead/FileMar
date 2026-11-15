use super::*;

fn german() -> Language {
    Language::from_code("de")
}

#[test]
fn fill_puts_args_in_order() {
    assert_eq!(fill("{} of {} items", &[&3, &"10"]), "3 of 10 items");
}

#[test]
fn fill_keeps_escaped_braces() {
    assert_eq!(fill("{{x}} {}", &[&1]), "{x} 1");
}

#[test]
fn fill_leaves_missing_args_empty() {
    assert_eq!(fill("{} {}", &[&1]), "1 ");
}

#[test]
fn language_from_os_locales() {
    assert_eq!(Language::from_code("de_AT.UTF-8"), german());
    assert_eq!(Language::from_code("de-DE"), german());
    assert_eq!(Language::from_code("en_US"), Language::ENGLISH);
    assert_eq!(Language::from_code("xx"), Language::ENGLISH);
    assert_eq!(Language::from_code(""), Language::ENGLISH);
}

#[test]
fn languages_have_codes_and_names() {
    assert_eq!(german().code(), "de");
    assert_eq!(german().native_name(), "Deutsch");
    assert_eq!(Language::ENGLISH.native_name(), "English");
    assert_eq!(Language::all().next(), Some(Language::ENGLISH));
    assert!(Language::all().any(|l| l == german()));
}

#[test]
fn setting_wins_over_system_language() {
    assert_eq!(Language::resolve("", "de"), german());
    assert_eq!(Language::resolve("en", "de"), Language::ENGLISH);
}

#[test]
fn texts_come_from_the_catalog() {
    assert_eq!(german().text("common.cancel"), "Abbrechen");
    assert_eq!(Language::ENGLISH.text("common.cancel"), "Cancel");
}

#[test]
fn unknown_ids_show_themselves() {
    assert_eq!(german().text("no.such_id"), "no.such_id");
    assert_eq!(german().plural("no.such_id", 2), "no.such_id");
}

#[test]
fn plural_forms_follow_the_count() {
    assert_eq!(Language::ENGLISH.plural("common.items", 1), "{} item");
    assert_eq!(Language::ENGLISH.plural("common.items", 0), "{} items");
    assert_eq!(german().plural("common.items", 2), "{} Elemente");
}

#[test]
fn catalogs_are_sorted_for_binary_search() {
    for file in &FILES {
        assert!(file.texts.windows(2).all(|w| w[0].0 < w[1].0), "{}", file.code);
    }
}

#[test]
fn number_marks_follow_the_language() {
    assert_eq!(Language::ENGLISH.number_marks(), (",", '.'));
    assert_eq!(german().number_marks(), (".", ','));
}

#[test]
fn number_marks_from_the_translated_number() {
    assert_eq!(number_marks("1,234.5"), (",", '.'));
    assert_eq!(number_marks("1.234,5"), (".", ','));
    assert_eq!(number_marks("1\u{202f}234,5"), ("\u{202f}", ','));
    assert_eq!(number_marks("1234,5"), ("", ','));
    assert_eq!(number_marks("nonsense"), (",", '.'));
}
