use super::*;

const SAMPLE: &str = r#"# German texts of filemar.
msgid ""
msgstr ""
"Language: de\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

# kept note
#. TRANSLATORS: a menu item
#: crates/x.rs:1
msgid "Open"
msgstr "Öffnen"

#, fuzzy
msgid "Say \"hi\"\n"
msgstr ""
"Sag "
"\"hallo\"\n"

msgctxt "short date"
msgid "%-m/%-d/%Y"
msgstr "%d.%m.%Y"

msgid "{} item"
msgid_plural "{} items"
msgstr[0] "{} Element"
msgstr[1] "{} Elemente"

#~ msgid "Old"
#~ msgstr "Alt"
"#;

#[test]
fn parses_header_entries_and_plurals() {
    let c = Catalog::parse(SAMPLE).unwrap();
    assert_eq!(c.field("language"), Some("de"));
    assert_eq!(c.field("Plural-Forms"), Some("nplurals=2; plural=(n != 1);"));
    assert_eq!(c.notes, ["German texts of filemar."]);
    assert_eq!(c.entries.len(), 4);
    let open = &c.entries[0];
    assert_eq!((open.id.as_str(), open.strings[0].as_str()), ("Open", "Öffnen"));
    assert_eq!(open.notes, ["kept note"]);
    assert_eq!(open.comments, ["TRANSLATORS: a menu item"]);
    let hi = &c.entries[1];
    assert_eq!((hi.id.as_str(), hi.strings[0].as_str(), hi.fuzzy), ("Say \"hi\"\n", "Sag \"hallo\"\n", true));
    assert!(!hi.translated());
    assert_eq!(c.entries[2].context.as_deref(), Some("short date"));
    assert_eq!(c.entries[3].plural.as_deref(), Some("{} items"));
    assert_eq!(c.entries[3].strings, ["{} Element", "{} Elemente"]);
}

#[test]
fn write_then_parse_gives_the_same_catalog() {
    let c = Catalog::parse(SAMPLE).unwrap();
    assert_eq!(Catalog::parse(&c.write()).unwrap(), c);
}

#[test]
fn reports_errors_with_their_line() {
    let e = Catalog::parse("msgid \"a\"\nmsgstr \"b\"\nmsgid \"c\"\n").unwrap_err();
    assert_eq!(e.line, 3);
    let e = Catalog::parse("msgid \"a\"\nmsgfoo \"b\"\n").unwrap_err();
    assert_eq!(e.line, 2);
    assert!(Catalog::parse("msgid \"a\nmsgstr \"\"\n").is_err());
    assert!(Catalog::parse("msgid \"a\"\nmsgstr \"b\" x\n").is_err());
}

#[test]
fn set_field_replaces_or_adds() {
    let mut c = Catalog::default();
    c.set_field("Language", "de");
    c.set_field("language", "fr");
    assert_eq!(c.header, [("Language".to_owned(), "fr".to_owned())]);
}
