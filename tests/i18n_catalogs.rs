//! The translation catalogs agree with the source: the template `filemar.pot` holds exactly the message ids of the
//! code, every language catalog exactly the template's ids, English and German give every id its text (project
//! rule), every `tf!` / `tn!` fills as many placeholders as its English text has, and all catalogs have sound
//! headers, plural forms and placeholders (the same as English).

use filemar_i18n::workspace::{self, CATALOGS};

const UPDATE: &str = "cargo run -p filemar-i18n -- update";

#[test]
fn catalogs_match_the_source() {
    let root = workspace::repo_root();
    let stale: Vec<String> = workspace::wanted(&root)
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .filter(|(path, text)| std::fs::read_to_string(path).ok().as_deref() != Some(text.as_str()))
        .map(|(path, _)| path.strip_prefix(&root).unwrap_or(&path).display().to_string())
        .collect();
    assert!(stale.is_empty(), "out of date: {}; run `{UPDATE}`", stale.join(", "));
}

#[test]
fn english_and_german_have_every_text() {
    let root = workspace::repo_root();
    for code in ["en", "de"] {
        let path = root.join(CATALOGS).join(format!("{code}.po"));
        let catalog = workspace::read(&path).unwrap_or_else(|e| panic!("{e}"));
        let missing: Vec<&str> = catalog.entries.iter().filter(|e| !e.translated()).map(|e| e.id.as_str()).collect();
        assert!(
            missing.is_empty(),
            "{} id(s) without a text in {CATALOGS}/{code}.po (after `{UPDATE}`): {:?}",
            missing.len(),
            &missing[..missing.len().min(20)]
        );
    }
}

#[test]
fn calls_fill_every_placeholder() {
    let root = workspace::repo_root();
    let english = workspace::english(&root).unwrap_or_else(|e| panic!("{e}"));
    let problems = workspace::call_problems(&workspace::uses(&root).unwrap_or_else(|e| panic!("{e}")), &english);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn catalogs_are_sound() {
    let root = workspace::repo_root();
    let english = workspace::english(&root).unwrap_or_else(|e| panic!("{e}"));
    let mut problems = Vec::new();
    for (code, path) in workspace::languages(&root) {
        let shown = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
        match workspace::read(&path) {
            Ok(catalog) => {
                if catalog.field("X-Native-Name").is_none_or(str::is_empty) {
                    problems.push(format!("{shown}: no X-Native-Name in the header"));
                }
                let found = workspace::problems(&catalog, &code, &english);
                problems.extend(found.into_iter().map(|p| format!("{shown}: {p}")));
            }
            Err(e) => problems.push(e),
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
