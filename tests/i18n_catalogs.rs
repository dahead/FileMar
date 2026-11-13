//! The translation catalogs agree with the source: the template `filemar.pot` holds exactly the texts of the code,
//! every language catalog exactly the template's texts, German translates every one of them (project rule), and
//! all catalogs, the plugins' included, have sound headers, plural forms and placeholders.

use filemar_i18n::workspace::{self, CATALOGS};
use std::path::Path;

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
fn german_translates_every_text() {
    let root = workspace::repo_root();
    let catalog = workspace::read(&root.join(CATALOGS).join("de.po")).unwrap_or_else(|e| panic!("{e}"));
    let missing: Vec<&str> = catalog.entries.iter().filter(|e| !e.translated()).map(|e| e.id.as_str()).collect();
    assert!(
        missing.is_empty(),
        "{} text(s) without German in {CATALOGS}/de.po (after `{UPDATE}`): {:?}",
        missing.len(),
        &missing[..missing.len().min(20)]
    );
}

#[test]
fn catalogs_are_sound() {
    let root = workspace::repo_root();
    let mut problems = Vec::new();
    let mut check = |dir: &Path, own: bool| {
        for (code, path) in workspace::catalogs_in(dir) {
            let shown = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
            match workspace::read(&path) {
                Ok(catalog) => {
                    if own && catalog.field("X-Native-Name").is_none_or(str::is_empty) {
                        problems.push(format!("{shown}: no X-Native-Name in the header"));
                    }
                    problems.extend(workspace::problems(&catalog, &code).into_iter().map(|p| format!("{shown}: {p}")));
                }
                Err(e) => problems.push(e),
            }
        }
    };
    check(&root.join(CATALOGS), true);
    for plugin in std::fs::read_dir(root.join("plugins")).into_iter().flatten().flatten() {
        check(&plugin.path().join("i18n"), false);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
