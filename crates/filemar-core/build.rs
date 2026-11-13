//! Builds the translation catalogs (`i18n/<code>.po`) into filemar: checks each one (syntax, header, plural forms,
//! placeholders) and lists them for `src/i18n` in `$OUT_DIR/languages.rs`. A new file there is a new language.

use filemar_i18n::workspace;
use std::fmt::Write;
use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n");
    println!("cargo:rerun-if-changed={}", dir.display());
    let catalogs = workspace::catalogs_in(&dir);
    let mut out = String::new();
    let _ = writeln!(out, "const COUNT: usize = {};", catalogs.len());
    let _ = writeln!(out, "static FILES: [File; COUNT] = [");
    for (code, path) in catalogs {
        println!("cargo:rerun-if-changed={}", path.display());
        let catalog = workspace::read(&path).unwrap_or_else(|e| panic!("{e}"));
        let problems = workspace::problems(&catalog, &code);
        assert!(problems.is_empty(), "{}:\n{}", path.display(), problems.join("\n"));
        let name = catalog.field("X-Native-Name").filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| panic!("{}: no X-Native-Name in the header", path.display()));
        let source = path.display().to_string();
        let _ = writeln!(out, "    File {{ code: {code:?}, name: {name:?}, source: include_str!({source:?}) }},");
    }
    out.push_str("];\n");
    let target = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("languages.rs");
    std::fs::write(&target, out).expect("languages.rs");
}
