//! The workspace's sources: every package under `crates/`, its library and binary targets, and every file reached
//! from a target's root through `mod` declarations, parsed with `syn`. `3rdparty/` and build scripts are not read.

use crate::facts::{self, Facts};
use std::path::{Path, PathBuf};

pub(crate) struct Package {
    /// `filemar-core`.
    pub(crate) name: String,
    /// Other workspace packages it depends on (any dependency section).
    pub(crate) deps: Vec<String>,
}

pub(crate) struct Target {
    /// The crate name in paths: `filemar_core`; a binary beside a library gets `_bin` appended.
    pub(crate) name: String,
    pub(crate) library: bool,
}

pub(crate) struct SourceFile {
    pub(crate) target: usize,
    pub(crate) module: Vec<String>,
    /// Relative to the workspace root, with `/`.
    pub(crate) path: String,
    pub(crate) lines: usize,
    pub(crate) facts: Facts,
}

pub(crate) struct Workspace {
    pub(crate) packages: Vec<Package>,
    pub(crate) targets: Vec<Target>,
    pub(crate) files: Vec<SourceFile>,
}

/// Reads every package under `root/crates`.
pub(crate) fn load(root: &Path) -> Result<Workspace, String> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root.join("crates"))
        .map_err(|e| format!("crates/: {e}"))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("Cargo.toml").is_file())
        .collect();
    dirs.sort();
    let mut ws = Workspace { packages: Vec::new(), targets: Vec::new(), files: Vec::new() };
    for dir in &dirs {
        let manifest = read(&dir.join("Cargo.toml"))?;
        let name = package_name(&manifest).ok_or_else(|| format!("{}: no package name", dir.display()))?;
        ws.packages.push(Package { name: name.clone(), deps: workspace_deps(&manifest) });
        let lib = dir.join("src/lib.rs");
        let main = dir.join("src/main.rs");
        let crate_name = name.replace('-', "_");
        if lib.is_file() {
            add_target(&mut ws, root, crate_name.clone(), true, &lib)?;
        }
        if main.is_file() {
            let bin = if lib.is_file() { format!("{crate_name}_bin") } else { crate_name };
            add_target(&mut ws, root, bin, false, &main)?;
        }
    }
    Ok(ws)
}

fn add_target(ws: &mut Workspace, root: &Path, name: String, library: bool, file: &Path) -> Result<(), String> {
    let target = ws.targets.len();
    ws.targets.push(Target { name, library });
    let mut pending = vec![(file.to_path_buf(), Vec::new())];
    while let Some((path, module)) = pending.pop() {
        let text = read(&path)?;
        let parsed = syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let facts = facts::collect(&parsed, module.clone());
        let dir = child_dir(&path);
        for decl in facts.mods.iter().filter(|d| !d.inline && !d.path_attr) {
            let mut sub = dir.clone();
            sub.extend(&decl.parent[module.len()..]);
            let (flat, nested) = (sub.join(format!("{}.rs", decl.name)), sub.join(&decl.name).join("mod.rs"));
            let found = [flat, nested].into_iter().find(|p| p.is_file());
            let found =
                found.ok_or_else(|| format!("{}:{}: no file for mod {}", path.display(), decl.line, decl.name))?;
            let mut child = decl.parent.clone();
            child.push(decl.name.clone());
            pending.push((found, child));
        }
        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        ws.files.push(SourceFile { target, module, path: rel, lines: text.lines().count(), facts });
    }
    Ok(())
}

/// The folder a file's `mod x;` declarations look in: next to `mod.rs`, `lib.rs` and `main.rs`, else in the folder
/// named like the file.
fn child_dir(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("")).to_path_buf();
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    if matches!(stem, "mod" | "lib" | "main") { parent } else { parent.join(stem) }
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn package_name(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package && let Some(value) = line.strip_prefix("name") {
            return Some(value.trim_start().trim_start_matches('=').trim().trim_matches('"').to_owned());
        }
    }
    None
}

/// The `filemar-*` packages named in any dependency section.
fn workspace_deps(manifest: &str) -> Vec<String> {
    let mut in_deps = false;
    let mut deps = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_deps = line.contains("dependencies");
        } else if in_deps && line.starts_with("filemar-") {
            let name: String = line.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
            if !deps.contains(&name) {
                deps.push(name);
            }
        }
    }
    deps
}
