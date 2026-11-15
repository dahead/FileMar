//! `filemar-i18n`: keeps filemar's translation catalogs in step with the source.
//!
//! ```text
//! cargo run -p filemar-i18n -- update        # extract the message ids: rewrite filemar.pot and every <code>.po
//! cargo run -p filemar-i18n -- check         # exit code 1 when update would change a file, a catalog is broken
//!                                            # or a call fills another number of placeholders than English has
//! cargo run -p filemar-i18n -- status        # translated texts per language
//! cargo run -p filemar-i18n -- new fr Français "nplurals=2; plural=(n > 1);"   # a new language
//! ```

use filemar_i18n::workspace::{self, CATALOGS};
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
    for (path, text) in workspace::wanted(root)? {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("updated {}", path.strip_prefix(root).unwrap_or(&path).display());
        }
    }
    status(root)
}

fn check(root: &Path) -> Result<(), String> {
    let mut failures = Vec::new();
    for (path, text) in workspace::wanted(root)? {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            failures.push(format!("{} is out of date", path.strip_prefix(root).unwrap_or(&path).display()));
        }
    }
    let english = workspace::english(root)?;
    failures.extend(workspace::call_problems(&workspace::uses(root)?, &english));
    for (code, path) in workspace::languages(root) {
        let catalog = workspace::read(&path)?;
        failures.extend(workspace::problems(&catalog, &code, &english).into_iter().map(|p| format!("{code}.po: {p}")));
    }
    if failures.is_empty() {
        println!("catalogs are up to date");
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
