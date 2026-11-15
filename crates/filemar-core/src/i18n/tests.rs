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
    assert_eq!(german().text("Cancel"), "Abbrechen");
    assert_eq!(Language::ENGLISH.text("Cancel"), "Cancel");
    assert_eq!(german().text("No such text in any catalog"), "No such text in any catalog");
}

#[test]
fn plural_forms_follow_the_count() {
    assert_eq!(Language::ENGLISH.plural("{} item", "{} items", 1), "{} item");
    assert_eq!(Language::ENGLISH.plural("{} item", "{} items", 0), "{} items");
    assert_eq!(german().plural("Untranslated {} thing", "Untranslated {} things", 2), "Untranslated {} things");
}

#[test]
fn number_marks_follow_the_language() {
    assert_eq!(Language::ENGLISH.number_marks(), (",", '.'));
    assert_eq!(german().number_marks(), (".", ','));
}
