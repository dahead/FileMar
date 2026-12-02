//! Builds the translation catalogs (`i18n/<code>.po`) into the runtime: checks each one against English (syntax,
//! header, plural forms, placeholders) and writes them for `src/runtime.rs` to `$OUT_DIR/languages.rs` as static
//! tables sorted by message id, so a text is a binary search away and nothing is parsed or allocated at run time.
//! English (`en.po`) comes first; a new file there is a new language. A build script cannot use its own crate, so it
//! includes the catalog model and the plural rules by path.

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

use gettext::ENGLISH;
use plural::PluralRule;
use std::fmt::Write;
use std::path::Path;

/// The number of plural forms a `Plural-Forms` header declares (an error when its rule does not parse).
fn plural_forms(header: &str) -> Result<usize, String> {
    PluralRule::parse(header).map(|rule| rule.count())
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut catalogs = gettext::catalogs_in(&dir);
    let english_at = catalogs.iter().position(|(code, _)| code == ENGLISH);
    let english_at = english_at.unwrap_or_else(|| panic!("{}: no {ENGLISH}.po", dir.display()));
    let first = catalogs.remove(english_at);
    catalogs.insert(0, first);
    let english = gettext::read(&catalogs[0].1).unwrap_or_else(|e| panic!("{e}"));
    let mut out = String::new();
    let _ = writeln!(out, "const COUNT: usize = {};", catalogs.len());
    let _ = writeln!(out, "static FILES: [File; COUNT] = [");
    for (code, path) in &catalogs {
        println!("cargo:rerun-if-changed={}", path.display());
        let catalog = gettext::read(path).unwrap_or_else(|e| panic!("{e}"));
        let problems = gettext::problems(&catalog, code, &english, plural_forms);
        assert!(problems.is_empty(), "{}:\n{}", path.display(), problems.join("\n"));
        let name = catalog.field("X-Native-Name").filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| panic!("{}: no X-Native-Name in the header", path.display()));
        let plural = catalog.field("Plural-Forms").unwrap_or_default();
        let _ = writeln!(out, "    File {{ code: {code:?}, name: {name:?}, plural: {plural:?}, texts: &[");
        // Untranslated and fuzzy texts are left out, so they fall back to English.
        let mut texts: Vec<_> = catalog.entries.iter().filter(|e| e.translated()).collect();
        texts.sort_by(|a, b| a.id.cmp(&b.id));
        for e in texts {
            let _ = writeln!(out, "        ({:?}, &{:?}),", e.id, e.strings);
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\n");
    let target = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("languages.rs");
    std::fs::write(&target, out).expect("languages.rs");
}
