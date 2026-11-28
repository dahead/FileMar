//! `report`: the measurements of docs/architecture.md part A as Markdown tables (per crate, the cycles, the types
//! with the most methods).

use crate::graph;
use crate::model::{Model, module_path};
use crate::rules::Rules;
use std::collections::BTreeSet;
use std::fmt::Write;

pub(crate) fn render(model: &Model, rules: &Rules) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "| crate | files | lines | files > 400 | files > {} | types | types with spread | spread impls | types > {} methods | structs > {} fields | statics |",
        rules.max_lines, rules.max_methods, rules.max_fields
    );
    let _ = writeln!(out, "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for (t, target) in model.ws.targets.iter().enumerate() {
        let files: Vec<_> = model.ws.files.iter().filter(|f| f.target == t).collect();
        let lines: usize = files.iter().map(|f| f.lines).sum();
        let over = |n: usize| files.iter().filter(|f| f.lines > n).count();
        let types: Vec<_> = model.types.iter().filter(|ty| ty.target == t).collect();
        let spread_impls = |ty: &&crate::model::TypeInfo| ty.impls.iter().filter(|i| i.file != ty.file).count();
        let spread_types = types.iter().filter(|ty| spread_impls(ty) > 0).count();
        let spread: usize = types.iter().map(spread_impls).sum();
        let big_methods = types.iter().filter(|ty| ty.methods > rules.max_methods).count();
        let big_fields = types.iter().filter(|ty| ty.fields.len() > rules.max_fields).count();
        let statics: usize = files.iter().map(|f| f.facts.statics.len()).sum();
        let _ = writeln!(
            out,
            "| {} | {} | {lines} | {} | {} | {} | {spread_types} | {spread} | {big_methods} | {big_fields} | {statics} |",
            target.name,
            files.len(),
            over(400),
            over(rules.max_lines),
            types.len()
        );
    }
    out.push_str(
        "\nCycles (nodes of each level's strongly connected components; `self` is the level's own items):\n\n",
    );
    for ((target, level), edges) in graph::levels(model) {
        for cycle in graph::cycles(&edges) {
            let at = module_path(&model.ws.targets[target].name, &level, None);
            let _ = writeln!(out, "- `{at}` ({}): {}", cycle.len(), cycle.join(", "));
            for ((from, to), uses) in edges.iter().filter(|((a, b), _)| cycle.contains(a) && cycle.contains(b)) {
                let _ = writeln!(out, "  - {from} → {to}: {} ({})", uses.count, uses.first);
            }
        }
    }
    out.push_str("\nTop-level edges (module → used modules with their uses):\n\n");
    for ((target, level), edges) in graph::levels(model).iter().filter(|((_, level), _)| level.is_empty()) {
        let _ = (level, writeln!(out, "`{}`:", model.ws.targets[*target].name));
        let mut from = "";
        for ((a, b), uses) in edges {
            if a != from {
                let _ = write!(out, "\n- {a} →");
                from = a;
            }
            let _ = write!(out, " {b} {}", uses.count);
        }
        out.push_str("\n\n");
    }
    out.push_str("\n| type | fields | inherent fns | files with inherent impl |\n|---|---:|---:|---:|\n");
    let mut ids: Vec<usize> = (0..model.types.len()).collect();
    ids.sort_by_key(|&id| std::cmp::Reverse(model.types[id].methods));
    for id in ids.into_iter().take(30) {
        let ty = &model.types[id];
        let files: BTreeSet<usize> = ty.impls.iter().map(|i| i.file).collect();
        let _ = writeln!(out, "| `{}` | {} | {} | {} |", model.type_path(id), ty.fields.len(), ty.methods, files.len());
    }
    out
}
