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
use gettext::{Catalog, CatalogFile, HeaderField, LanguageCode};
use std::path::Path;
use std::process::ExitCode;
use tool::{CATALOGS, GERMAN, Problem, Progress, ToolError, Warning};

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
    for file in tool::wanted(root, &tool::uses(root)?)? {
        if !file.is_written() {
            std::fs::write(&file.path, &file.text)
                .map_err(|error| ToolError::Write { path: file.path.clone(), error })?;
            println!("updated {}", file.path.strip_prefix(root).unwrap_or(&file.path).display());
        }
    }
    status(root)
}

fn check(root: &Path) -> Result<(), ToolError> {
    let uses = tool::uses(root)?;
    let english = tool::catalog(root, LanguageCode::ENGLISH)?;
    // Errors: what shows a raw id or a wrong text at run time.
    let mut failures = tool::missing_ids(&uses, &english);
    failures.extend(tool::call_problems(&uses, &english));
    for file in tool::languages(root) {
        let problems = gettext::problems(&file.read()?, &file.code, &english);
        failures.extend(problems.into_iter().map(|problem| Problem::Catalog { code: file.code.clone(), problem }));
    }
    // Warnings: leftovers that cost nothing at run time; `update` removes or rewrites them.
    let mut warnings: Vec<Warning> =
        tool::unused_ids(&uses, &english).into_iter().map(|id| Warning::UnusedId(id.clone())).collect();
    let german = tool::catalog(root, GERMAN)?;
    for id in tool::untranslated(&german, &english) {
        warnings.push(Warning::NoGermanText(id.clone()));
    }
    for file in tool::wanted(root, &uses)? {
        if !file.is_written() {
            warnings.push(Warning::OutOfDate(file.path.strip_prefix(root).unwrap_or(&file.path).to_path_buf()));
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
    for file in tool::languages(root) {
        let Progress { done, all } = Progress::of(&file.read()?);
        println!("{}: {done} of {all} texts translated", file.code);
    }
    Ok(())
}

fn new_language(root: &Path, code: &str, name: &str, plural: &str) -> Result<(), ToolError> {
    let file = CatalogFile::in_dir(&root.join(CATALOGS), LanguageCode::new(code));
    if file.path.exists() {
        return Err(ToolError::Exists(file.path));
    }
    let forms = PluralRule::parse(plural).map_err(ToolError::PluralRule)?.count();
    let mut catalog = Catalog { notes: vec![format!("{name} texts of filemar.")], ..Catalog::default() };
    catalog.header.set(HeaderField::Language, file.code.as_str());
    catalog.header.set(HeaderField::NativeName, name);
    catalog.header.set(HeaderField::ContentType, "text/plain; charset=UTF-8");
    catalog.header.set(HeaderField::PluralForms, plural);
    // The English texts to start from, marked fuzzy: translators see the text, filemar shows English until then.
    catalog.entries = tool::catalog(root, LanguageCode::ENGLISH)?.entries;
    for e in &mut catalog.entries {
        e.texts.set_forms(forms);
        e.fuzzy = true;
    }
    std::fs::write(&file.path, catalog.write()).map_err(|error| ToolError::Write { path: file.path.clone(), error })?;
    println!(
        "created {} with {} texts to translate (English, marked fuzzy)",
        file.path.display(),
        catalog.entries.len()
    );
    Ok(())
}
