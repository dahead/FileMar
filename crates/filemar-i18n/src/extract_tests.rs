use super::*;

fn ids(source: &str) -> Vec<String> {
    extract(source).unwrap().into_iter().map(|f| f.id).collect()
}

#[test]
fn finds_all_call_forms() {
    let found = extract(
        r#"
        let a = t("Open");
        let b = filemar_core::tf!(
            "{} of {} items",
            shown, total
        );
        const LABELS: &[&str] = &[tr_mark!("Red"), crate::tr_mark!("Blue")];
        let c = tn!("{} item", "{} items", n);
        let d = i18n::tn("1 file", "{} files", n);
        let e = tc("short date", "%-m/%-d/%Y");
        "#,
    )
    .unwrap();
    let ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["Open", "{} of {} items", "Red", "Blue", "{} item", "1 file", "%-m/%-d/%Y"]);
    assert_eq!(found[1].line, 4);
    assert_eq!(found[4].plural.as_deref(), Some("{} items"));
    assert_eq!(found[5].plural.as_deref(), Some("{} files"));
    assert_eq!(found[6].context.as_deref(), Some("short date"));
}

#[test]
fn skips_comments_other_literals_and_test_code() {
    let source = r##"
        /// Use t("Doc text") for texts.
        /* t("Block") /* nested */ t("Still block") */
        let raw = r#"t("Raw")"#;
        let quote = '"'; let esc = '\''; let label: &'static str = t("After chars");
        let bytes = b"t(\"Bytes\")";
        fn other<'a>(x: &'a str) { x.t("No literal") ; t(name) }
        #[cfg(test)]
        mod tests { fn f() { t("In test") } }
        #[cfg(test)]
        #[path = "x_tests.rs"]
        mod more;
        #[cfg(test)]
        fn helper() { t("Helper") }
        let last = t("Last");
    "##;
    assert_eq!(ids(source), ["After chars", "No literal", "Last"]);
}

#[test]
fn resolves_escapes_and_line_continuations() {
    let source = "t(\"Say \\\"hi\\\"\\n\\u{2026}\"); t(\"one \\\n          two\");";
    assert_eq!(ids(source), ["Say \"hi\"\n\u{2026}", "one two"]);
}

#[test]
fn translators_comments_go_along() {
    let found = extract(
        "// TRANSLATORS: strftime pattern\nlet a = tc(\"short date\", \"%-m/%-d/%Y\");\n\nlet b = t(\"Plain\");\n",
    )
    .unwrap();
    assert_eq!(found[0].comment.as_deref(), Some("TRANSLATORS: strftime pattern"));
    assert_eq!(found[1].comment, None);
}

#[test]
fn unterminated_string_is_an_error() {
    assert!(extract("t(\"open").is_err());
}
