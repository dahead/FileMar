//! The rules file (`crates/filemar-arch/rules.txt`), one rule per line, `#` starts a comment:
//!
//! ```text
//! limit fields 12 | limit methods 30 | limit lines 600
//! crate-edge <package> <package>               an allowed Cargo dependency between workspace packages
//! layer <crate> <n> <module>…                  top-level modules of a crate in layer n (higher uses lower);
//!                                              `self` is the crate root's own items (default: the top)
//! same-layer <crate> <module> <module>         an allowed edge inside one layer
//! static <crate>::<module>::<NAME> <reason>    an allowed static or thread_local
//! thread <file or folder prefix> <reason>      where threads may be started
//! except <kind> <subject> <reason>             a finding that is allowed (records, frozen formats)
//! clean <crate>[::<module>]                    a migrated area: findings there fail even if in the baseline
//! ```

use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Rules {
    pub(crate) max_fields: usize,
    pub(crate) max_methods: usize,
    pub(crate) max_lines: usize,
    pub(crate) crate_edges: BTreeSet<(String, String)>,
    /// crate → top-level module → layer.
    pub(crate) layers: BTreeMap<String, BTreeMap<String, usize>>,
    pub(crate) same_layer: BTreeSet<(String, String, String)>,
    pub(crate) statics: BTreeSet<String>,
    pub(crate) thread_places: Vec<String>,
    pub(crate) exceptions: BTreeSet<(String, String)>,
    pub(crate) clean: Vec<String>,
}

/// Reads the rules; an unknown or malformed line is an error.
pub(crate) fn parse(text: &str) -> Result<Rules, String> {
    let mut rules = Rules { max_fields: 12, max_methods: 30, max_lines: 600, ..Rules::default() };
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let words: Vec<&str> = line.split_whitespace().collect();
        let bad = || format!("rules.txt:{}: cannot read `{raw}`", n + 1);
        match words.as_slice() {
            [] => {}
            ["limit", what, value] => {
                let value: usize = value.parse().map_err(|_| bad())?;
                match *what {
                    "fields" => rules.max_fields = value,
                    "methods" => rules.max_methods = value,
                    "lines" => rules.max_lines = value,
                    _ => return Err(bad()),
                }
            }
            ["crate-edge", from, to] => _ = rules.crate_edges.insert(((*from).into(), (*to).into())),
            ["layer", krate, layer, modules @ ..] => {
                let layer: usize = layer.parse().map_err(|_| bad())?;
                let map = rules.layers.entry((*krate).into()).or_default();
                modules.iter().for_each(|m| _ = map.insert((*m).into(), layer));
            }
            ["same-layer", krate, from, to] => {
                _ = rules.same_layer.insert(((*krate).into(), (*from).into(), (*to).into()));
            }
            ["static", path, _reason, ..] => _ = rules.statics.insert((*path).into()),
            ["thread", place, _reason, ..] => rules.thread_places.push((*place).into()),
            ["except", kind, subject, _reason, ..] => _ = rules.exceptions.insert(((*kind).into(), (*subject).into())),
            ["clean", area] => rules.clean.push((*area).into()),
            _ => return Err(bad()),
        }
    }
    Ok(rules)
}

/// Whether `path` (`crate::a::b` or `crate::a::b::Item`) lies in the area `area` (`crate::a`).
pub(crate) fn within(path: &str, area: &str) -> bool {
    path == area || path.strip_prefix(area).is_some_and(|rest| rest.starts_with("::"))
}
