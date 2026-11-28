//! `filemar-i18n`: keeps filemar's translation catalogs in step with the source.
//!
//! ```text
//! cargo run -p filemar-i18n -- update        # extract the message ids: rewrite filemar.pot and every <code>.po
//! cargo run -p filemar-i18n -- check         # exit code 1 when the code uses an id without English text, a
//!                                            # catalog is broken or a call fills another number of placeholders
//!                                            # than English has; warns about ids no code uses, ids without a
//!                                            # German text and stale files
//! cargo run -p filemar-i18n -- status        # translated texts per language
//! cargo run -p filemar-i18n -- new fr Français "nplurals=2; plural=(n > 1);"   # a new language
//! ```
#![allow(clippy::print_stderr, reason = "a command-line tool reports its errors on stderr")]

use filemar_i18n::workspace::{self, CATALOGS, ENGLISH, GERMAN};
use filemar_i18n::{Catalog, PluralRule};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = workspace::repo_root();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["update"] => update(&root),
        ["check"] => check(&root),
        ["status"] => status(&root),
        ["new", code, name, plural] => new_language(&root, code, name, plural),
        _ => Err("usage: filemar-i18n update | check | status | new <code> <native name> <plural forms>".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn update(root: &Path) -> Result<(), String> {
    for (path, text) in workspace::wanted(root, &workspace::uses(root)?)? {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("updated {}", path.strip_prefix(root).unwrap_or(&path).display());
        }
    }
    status(root)
}

fn check(root: &Path) -> Result<(), String> {
    let uses = workspace::uses(root)?;
    let english = workspace::english(root)?;
    // Errors: what shows a raw id or a wrong text at run time.
    let mut failures = workspace::missing_ids(&uses, &english);
    failures.extend(workspace::call_problems(&uses, &english));
    for (code, path) in workspace::languages(root) {
        let catalog = workspace::read(&path)?;
        failures.extend(workspace::problems(&catalog, &code, &english).into_iter().map(|p| format!("{code}.po: {p}")));
    }
    // Warnings: leftovers that cost nothing at run time; `update` removes or rewrites them.
    let mut warnings: Vec<String> = workspace::unused_ids(&uses, &english)
        .into_iter()
        .map(|id| format!("\"{id}\" is in {ENGLISH}.po but no code uses it"))
        .collect();
    let german = workspace::read(&root.join(CATALOGS).join(format!("{GERMAN}.po")))?;
    for id in workspace::untranslated(&german, &english) {
        warnings.push(format!("\"{id}\" has no German text in {GERMAN}.po"));
    }
    for (path, text) in workspace::wanted(root, &uses)? {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            warnings.push(format!("{} is out of date", path.strip_prefix(root).unwrap_or(&path).display()));
        }
    }
    for w in &warnings {
        eprintln!("warning: {w}");
    }
    if failures.is_empty() {
        println!("every id the code uses has its English text");
        Ok(())
    } else {
        failures.push("run `cargo run -p filemar-i18n -- update` and give the new ids their texts".to_owned());
        Err(failures.join("\n"))
    }
}

fn status(root: &Path) -> Result<(), String> {
    for (code, path) in workspace::languages(root) {
        let (done, all) = workspace::progress(&workspace::read(&path)?);
        println!("{code}: {done} of {all} texts translated");
    }
    Ok(())
}

fn new_language(root: &Path, code: &str, name: &str, plural: &str) -> Result<(), String> {
    let dir = root.join(CATALOGS);
    let path = dir.join(format!("{code}.po"));
    if path.exists() {
        return Err(format!("{} exists already", path.display()));
    }
    let forms = PluralRule::parse(plural)?.count();
    let mut catalog = Catalog { notes: vec![format!("{name} texts of filemar.")], ..Catalog::default() };
    catalog.set_field("Language", code);
    catalog.set_field("X-Native-Name", name);
    catalog.set_field("Content-Type", "text/plain; charset=UTF-8");
    catalog.set_field("Plural-Forms", plural);
    // The English texts to start from, marked fuzzy: translators see the text, filemar shows English until then.
    catalog.entries = workspace::english(root)?.entries;
    for e in &mut catalog.entries {
        if e.plural.is_some() {
            let last = e.strings.last().cloned().unwrap_or_default();
            e.strings.resize(forms, last);
        }
        e.fuzzy = true;
    }
    std::fs::write(&path, catalog.write()).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("created {} with {} texts to translate (English, marked fuzzy)", path.display(), catalog.entries.len());
    Ok(())
}
