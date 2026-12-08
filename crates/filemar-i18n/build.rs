//! Builds the translation catalogs into the runtime: checks each one against English (syntax, header, plural forms,
//! placeholders) and writes them for the runtime as static tables (the plural rule, the texts sorted by message id), so a text is a binary search
//! away and nothing is parsed or allocated at run time. English comes first; a new catalog is a new language. A build
//! script cannot use its own crate, so it includes the catalog model and the plural rules by path.

#[allow(dead_code, unused_imports, reason = "the build script uses only the catalog model's reading and checks")]
#[path = "src/gettext/mod.rs"]
mod gettext;
#[allow(
    dead_code,
    unreachable_pub,
    reason = "the build script only parses the rules to check the plural forms; `pub` is the library's API"
)]
#[path = "src/plural.rs"]
mod plural;

use gettext::{HeaderField, LanguageCode};
// The catalog checks name the plural rules by the crate root, as in the tool, which takes them from the library.
use plural::{PluralRule, PluralRuleError};
use std::fmt::Write;
use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut catalogs = gettext::catalogs_in(&dir);
    let english_at = catalogs.iter().position(|file| file.code == LanguageCode::ENGLISH);
    let english_at =
        english_at.unwrap_or_else(|| panic!("{}: no {}", dir.display(), LanguageCode::ENGLISH.file_name()));
    let first = catalogs.remove(english_at);
    catalogs.insert(0, first);
    let english = catalogs[0].read().unwrap_or_else(|e| panic!("{e}"));
    let mut out = String::new();
    let _ = writeln!(out, "const COUNT: usize = {};", catalogs.len());
    let _ = writeln!(out, "static FILES: [File; COUNT] = [");
    for file in &catalogs {
        let path = file.path.display();
        println!("cargo:rerun-if-changed={path}");
        let catalog = file.read().unwrap_or_else(|e| panic!("{e}"));
        let problems: Vec<String> =
            gettext::problems(&catalog, &file.code, &english).iter().map(ToString::to_string).collect();
        assert!(problems.is_empty(), "{path}:\n{}", problems.join("\n"));
        let name = catalog.header.get(HeaderField::NativeName).filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| panic!("{path}: no {} in the header", HeaderField::NativeName.name()));
        // The checks above passed, so the header has a rule that parses.
        let plural = catalog.plural_rule().and_then(Result::ok).unwrap_or_else(|| panic!("{path}: no plural rule"));
        let (code, plural) = (file.code.as_str(), plural.source());
        let _ = writeln!(out, "    File {{ code: {code:?}, name: {name:?}, plural: {plural}, texts: &[");
        // Untranslated and fuzzy texts are left out, so they fall back to English.
        let mut texts: Vec<_> = catalog.entries.iter().filter(|e| e.translated()).collect();
        texts.sort_by(|a, b| a.id.cmp(&b.id));
        for e in texts {
            let _ = writeln!(out, "        ({:?}, &{:?}),", e.id.as_str(), e.texts.strings());
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\n");
    let target = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("languages.rs");
    std::fs::write(&target, out).expect("languages.rs");
}
