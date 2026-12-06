//! `filemar-i18n`: keeps filemar's translation catalogs in step with the source.
//!
//! ```text
//! cargo run -p filemar-i18n -- update        # extract the message ids: rewrite the template and every catalog
//! cargo run -p filemar-i18n -- check         # exit code 1 when the code uses an id without English text, a
//!                                            # catalog is broken or a call fills another number of placeholders
//!                                            # than English has; warns about ids no code uses, ids without a
//!                                            # German text and stale files
//! cargo run -p filemar-i18n -- status        # translated texts per language
//! cargo run -p filemar-i18n -- new fr Français "nplurals=2; plural=(n > 1);"   # a new language
//! ```

mod gettext;
mod tool;

// The catalog checks name the plural rules by the crate root, as in the build script, which includes them by path.
use filemar_i18n::{PluralRule, PluralRuleError};
use gettext::Catalog;
use std::path::Path;
use std::process::ExitCode;
use tool::{CATALOGS, GERMAN, Problem, ToolError, Warning};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = tool::repo_root();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["update"] => update(&root),
        ["check"] => check(&root),
        ["status"] => status(&root),
        ["new", code, name, plural] => new_language(&root, code, name, plural),
        _ => Err(ToolError::Usage),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn update(root: &Path) -> Result<(), ToolError> {
    for (path, text) in tool::wanted(root, &tool::uses(root)?)? {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            std::fs::write(&path, text).map_err(|error| ToolError::Write { path: path.clone(), error })?;
            println!("updated {}", path.strip_prefix(root).unwrap_or(&path).display());
        }
    }
    status(root)
}

fn check(root: &Path) -> Result<(), ToolError> {
    let uses = tool::uses(root)?;
    let english = tool::english(root)?;
    // Errors: what shows a raw id or a wrong text at run time.
    let mut failures = tool::missing_ids(&uses, &english);
    failures.extend(tool::call_problems(&uses, &english));
    for (code, path) in tool::languages(root) {
        let catalog = gettext::read(&path)?;
        let problems = gettext::problems(&catalog, &code, &english);
        failures.extend(problems.into_iter().map(|problem| Problem::Catalog { code: code.clone(), problem }));
    }
    // Warnings: leftovers that cost nothing at run time; `update` removes or rewrites them.
    let mut warnings: Vec<Warning> =
        tool::unused_ids(&uses, &english).into_iter().map(|id| Warning::UnusedId(id.to_owned())).collect();
    let german = gettext::read(&root.join(CATALOGS).join(format!("{GERMAN}.po")))?;
    for id in tool::untranslated(&german, &english) {
        warnings.push(Warning::NoGermanText(id.to_owned()));
    }
    for (path, text) in tool::wanted(root, &uses)? {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            warnings.push(Warning::OutOfDate(path.strip_prefix(root).unwrap_or(&path).to_path_buf()));
        }
    }
    for w in &warnings {
        eprintln!("warning: {w}");
    }
    if failures.is_empty() {
        println!("every id the code uses has its English text");
        Ok(())
    } else {
        Err(ToolError::Failed(failures))
    }
}

fn status(root: &Path) -> Result<(), ToolError> {
    for (code, path) in tool::languages(root) {
        let (done, all) = tool::progress(&gettext::read(&path)?);
        println!("{code}: {done} of {all} texts translated");
    }
    Ok(())
}

fn new_language(root: &Path, code: &str, name: &str, plural: &str) -> Result<(), ToolError> {
    let dir = root.join(CATALOGS);
    let path = dir.join(format!("{code}.po"));
    if path.exists() {
        return Err(ToolError::Exists(path));
    }
    let forms = PluralRule::parse(plural).map_err(ToolError::PluralRule)?.count();
    let mut catalog = Catalog { notes: vec![format!("{name} texts of filemar.")], ..Catalog::default() };
    catalog.set_field("Language", code);
    catalog.set_field("X-Native-Name", name);
    catalog.set_field("Content-Type", "text/plain; charset=UTF-8");
    catalog.set_field("Plural-Forms", plural);
    // The English texts to start from, marked fuzzy: translators see the text, filemar shows English until then.
    catalog.entries = tool::english(root)?.entries;
    for e in &mut catalog.entries {
        if e.plural.is_some() {
            let last = e.strings.last().cloned().unwrap_or_default();
            e.strings.resize(forms, last);
        }
        e.fuzzy = true;
    }
    std::fs::write(&path, catalog.write()).map_err(|error| ToolError::Write { path: path.clone(), error })?;
    println!("created {} with {} texts to translate (English, marked fuzzy)", path.display(), catalog.entries.len());
    Ok(())
}
