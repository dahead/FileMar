//! The checks of docs/architecture.md part C. Each finding has a kind, a key (what and where), a count (how much)
//! and the area it lies in (for clean areas); the baseline holds kind, key and count.

use crate::graph::{self, SELF};
use crate::model::{Model, module_path};
use crate::rules::{Rules, within};
use std::collections::BTreeMap;

pub(crate) struct Finding {
    pub(crate) kind: &'static str,
    pub(crate) key: String,
    pub(crate) count: usize,
    /// `file:line` of the first occurrence.
    pub(crate) at: String,
    /// `crate::module` it lies in.
    pub(crate) area: String,
}

/// Every finding, without the rules' exceptions, merged by kind and key.
pub(crate) fn run(model: &Model, rules: &Rules) -> Vec<Finding> {
    let mut out = Vec::new();
    crate_edges(model, rules, &mut out);
    edges_and_cycles(model, rules, &mut out);
    types(model, rules, &mut out);
    files(model, rules, &mut out);
    field_uses(model, &mut out);
    out.retain(|f| {
        let subject = f.key.split(' ').next().unwrap_or("");
        !rules.exceptions.iter().any(|(kind, s)| kind == f.kind && (within(subject, s) || within(&f.area, s)))
    });
    let mut merged: BTreeMap<(&'static str, String), Finding> = BTreeMap::new();
    for f in out {
        match merged.get_mut(&(f.kind, f.key.clone())) {
            Some(m) => m.count += f.count,
            None => _ = merged.insert((f.kind, f.key.clone()), f),
        }
    }
    merged.into_values().collect()
}

fn finding(kind: &'static str, key: String, count: usize, at: String, area: String) -> Finding {
    Finding { kind, key, count, at, area }
}

fn crate_edges(model: &Model, rules: &Rules, out: &mut Vec<Finding>) {
    for p in &model.ws.packages {
        for dep in p.deps.iter().filter(|d| !rules.crate_edges.contains(&(p.name.clone(), (*d).clone()))) {
            let area = p.name.replace('-', "_");
            out.push(finding("crate-edge", format!("{} {dep}", p.name), 1, format!("{}/Cargo.toml", p.name), area));
        }
    }
}

fn edges_and_cycles(model: &Model, rules: &Rules, out: &mut Vec<Finding>) {
    for ((target, level), edges) in graph::levels(model) {
        let krate = &model.ws.targets[target].name;
        let at = model.modules.get(&(target, level.clone())).map(|f| model.ws.files[*f].path.clone());
        let at = at.unwrap_or_default();
        let area = module_path(krate, &level, None);
        let in_cycles: usize = graph::cycles(&edges).iter().map(Vec::len).sum();
        if in_cycles > 0 {
            out.push(finding("cycle", area.clone(), in_cycles, at.clone(), area.clone()));
        }
        let Some(layers) = rules.layers.get(krate).filter(|_| level.is_empty()) else { continue };
        let layer = |m: &str| layers.get(m).copied().or((m == SELF).then_some(usize::MAX));
        for ((from, to), uses) in &edges {
            let allowed = match (layer(from), layer(to)) {
                (Some(a), Some(b)) => {
                    b < a || a == b && rules.same_layer.contains(&(krate.clone(), from.clone(), to.clone()))
                }
                _ => false,
            };
            if !allowed {
                let area = if from == SELF { krate.clone() } else { format!("{krate}::{from}") };
                out.push(finding("edge", format!("{krate} {from}->{to}"), uses.count, uses.first.clone(), area));
            }
        }
    }
}

fn types(model: &Model, rules: &Rules, out: &mut Vec<Finding>) {
    for (id, ty) in model.types.iter().enumerate() {
        let (path, key) = (model.type_path(id), model.type_key(id));
        let file = &model.ws.files[ty.file];
        let at = format!("{}:{}", file.path, ty.line);
        let mut by_file: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for imp in ty.impls.iter().filter(|i| i.file != ty.file) {
            let e = by_file.entry(imp.file).or_insert((0, imp.line));
            e.0 += imp.items;
        }
        for (f, (items, line)) in by_file {
            let other = &model.ws.files[f].path;
            out.push(finding("impl-outside", format!("{key} {other}"), items, format!("{other}:{line}"), path.clone()));
        }
        if ty.methods > rules.max_methods {
            out.push(finding("type-methods", key.clone(), ty.methods, at.clone(), path.clone()));
        }
        if !ty.is_struct {
            continue;
        }
        let open = ty.fields.iter().filter(|f| !f.private).count();
        if ty.mutates && open > 0 {
            out.push(finding("open-object", key.clone(), open, at.clone(), path.clone()));
        }
        if open > 0 && open < ty.fields.len() {
            out.push(finding("mixed-fields", key.clone(), open, at.clone(), path.clone()));
        }
        let children = file.facts.mods.iter().filter(|m| m.parent == file.module).count();
        if ty.mutates && open < ty.fields.len() && children > 0 {
            out.push(finding("object-with-children", key.clone(), children, at.clone(), path.clone()));
        }
        if ty.fields.len() > rules.max_fields {
            out.push(finding("type-fields", key.clone(), ty.fields.len(), at, path));
        }
    }
}

fn files(model: &Model, rules: &Rules, out: &mut Vec<Finding>) {
    for file in &model.ws.files {
        let target = &model.ws.targets[file.target];
        let area = module_path(&target.name, &file.module, None);
        let (path, facts) = (&file.path, &file.facts);
        let at = |line: usize| format!("{path}:{line}");
        if file.lines > rules.max_lines {
            out.push(finding("file-lines", path.clone(), file.lines, at(1), area.clone()));
        }
        for m in &facts.mods {
            if m.public && !m.parent.is_empty() && target.library {
                let key = module_path(&target.name, &m.parent, Some(&m.name));
                out.push(finding("pub-mod", key, 1, at(m.line), area.clone()));
            }
            if m.path_attr {
                out.push(finding("path-attr", path.clone(), 1, at(m.line), area.clone()));
            }
        }
        for s in &facts.statics {
            let key = module_path(&target.name, &s.module, Some(&s.name));
            if !rules.statics.contains(&key) {
                out.push(finding("static", key, 1, at(s.line), area.clone()));
            }
        }
        if let Some(first) = facts.threads.first()
            && !rules.thread_places.iter().any(|p| path.starts_with(p.as_str()))
        {
            out.push(finding("thread", path.clone(), facts.threads.len(), at(*first), area.clone()));
        }
        if let Some(first) = facts.settings_writes.first()
            && path != "crates/filemar/src/shared.rs"
        {
            out.push(finding("settings-write", path.clone(), facts.settings_writes.len(), at(*first), area.clone()));
        }
    }
}

/// The module whose subtree may use a type's fields: its own module, or for a type in a leaf file (no child modules,
/// where R5 puts objects) the context the leaf belongs to.
fn context(model: &Model, id: usize) -> &[String] {
    let ty = &model.types[id];
    let file = &model.ws.files[ty.file];
    let leaf = !file.facts.mods.iter().any(|m| m.parent == ty.module);
    if leaf && !ty.module.is_empty() { &ty.module[..ty.module.len() - 1] } else { &ty.module }
}

/// Uses of an object's non-private field outside the module subtree that defines the object (fields whose name
/// belongs to one struct only, so the use can be attributed), counted per type, so moving code keeps its key.
fn field_uses(model: &Model, out: &mut Vec<Finding>) {
    let unique = model.unique_fields();
    for file in &model.ws.files {
        for u in &file.facts.field_uses {
            let Some(&id) = unique.get(u.name.as_str()) else { continue };
            let ty = &model.types[id];
            let open = ty.fields.iter().any(|f| f.name.as_deref() == Some(u.name.as_str()) && !f.private);
            let inside = file.target == ty.target && u.module.starts_with(context(model, id));
            if ty.mutates && open && !inside {
                let (path, key) = (model.type_path(id), model.type_key(id));
                out.push(finding("open-field-use", key, 1, format!("{}:{}", file.path, u.line), path));
            }
        }
    }
}
