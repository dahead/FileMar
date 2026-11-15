use super::*;

fn ids(source: &str) -> Vec<String> {
    extract(source).unwrap().into_iter().map(|f| f.id).collect()
}

#[test]
fn finds_all_call_forms() {
    let found = extract(
        r#"
        let a = t("common.open");
        let b = filemar_core::tf!(
            "find.shown_of_items",
            shown, total
        );
        const LABELS: &[&str] = &[tr_mark!("common.red"), crate::tr_mark!("common.blue")];
        let c = tn!("common.items", n);
        let d = i18n::tn("props.files", n);
        "#,
    )
    .unwrap();
    let ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["common.open", "find.shown_of_items", "common.red", "common.blue", "common.items", "props.files"]);
    assert_eq!(found[1].line, 4);
    assert!(found[4].plural && found[5].plural && !found[0].plural);
}

#[test]
fn counts_the_values_that_fill_placeholders() {
    let args = |source: &str| extract(source).unwrap()[0].args;
    assert_eq!(args(r#"t("a.b")"#), None);
    assert_eq!(args(r#"tf!("a.b")"#), Some(0));
    assert_eq!(args(r#"tf!("a.b", x.len(), f(a, [b, c]),)"#), Some(2));
    assert_eq!(args(r#"tn!("a.b", n)"#), Some(1));
    assert_eq!(args(r#"tn!("a.b", n, shown, total)"#), Some(2));
    assert_eq!(args(r#"i18n::tn("a.b", n)"#), None);
}

#[test]
fn skips_comments_other_literals_and_test_code() {
    let source = r##"
        /// Use t("doc.text") for texts.
        /* t("block.a") /* nested */ t("block.b") */
        let raw = r#"t("raw.a")"#;
        let quote = '"'; let esc = '\''; let label: &'static str = t("after.chars");
        let bytes = b"t(\"bytes.a\")";
        fn other<'a>(x: &'a str) { x.t("no.literal") ; t(name) }
        #[cfg(test)]
        mod tests { fn f() { t("in.test") } }
        #[cfg(test)]
        #[path = "x_tests.rs"]
        mod more;
        #[cfg(test)]
        fn helper() { t("helper.a") }
        let last = t("last.a");
    "##;
    assert_eq!(ids(source), ["after.chars", "no.literal", "last.a"]);
}

#[test]
fn resolves_escapes_and_line_continuations() {
    let source = "t(\"say.\\u{68}i\"); t(\"one.\\\n          two\");";
    assert_eq!(ids(source), ["say.hi", "one.two"]);
}

#[test]
fn translators_comments_go_along() {
    let found = extract(
        "// TRANSLATORS: strftime pattern\nlet a = t(\"date.pattern_short\");\n\nlet b = t(\"common.plain\");\n",
    )
    .unwrap();
    assert_eq!(found[0].comment.as_deref(), Some("TRANSLATORS: strftime pattern"));
    assert_eq!(found[1].comment, None);
}

#[test]
fn unterminated_string_is_an_error() {
    assert!(extract("t(\"open").is_err());
}
