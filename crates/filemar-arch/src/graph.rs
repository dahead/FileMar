//! Module edges and cycles. Every path and `use` inside a crate that lands in another module of the same crate is an
//! edge, counted at each level of the module tree: at the level of module `m`, the nodes are `m`'s direct children
//! and `m` itself (`self`, its own items); a use from inside child `a`'s subtree of something in child `b`'s subtree
//! is the edge `a → b`, a use of `m`'s own items from inside `a` is `a → self`.

use crate::model::Model;
use std::collections::{BTreeMap, BTreeSet};

/// The node of a level that stands for the level module's own items.
pub(crate) const SELF: &str = "self";

/// The uses behind one edge: how many, and where the first one is (`file:line`).
pub(crate) struct Uses {
    pub(crate) count: usize,
    pub(crate) first: String,
}

/// (from node, to node) → uses.
pub(crate) type Edges = BTreeMap<(String, String), Uses>;

/// (target, level module) → its edges.
pub(crate) type Levels = BTreeMap<(usize, Vec<String>), Edges>;

/// Every edge at every level.
pub(crate) fn levels(model: &Model) -> Levels {
    let mut levels = Levels::new();
    for file in &model.ws.files {
        for path in &file.facts.paths {
            let Some(to) = model.resolve(file.target, &path.module, &path.segments) else { continue };
            let at = || format!("{}:{}", file.path, path.line);
            add(&mut levels, file.target, &path.module, &to.module, at);
        }
    }
    levels
}

fn add(levels: &mut Levels, target: usize, from: &[String], to: &[String], at: impl FnOnce() -> String) {
    let common = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    if common == from.len() && common == to.len() {
        return;
    }
    let node = |m: &[String]| m.get(common).cloned().unwrap_or_else(|| SELF.to_owned());
    let edges = levels.entry((target, from[..common].to_vec())).or_default();
    edges.entry((node(from), node(to))).or_insert_with(|| Uses { count: 0, first: at() }).count += 1;
}

/// The strongly connected components with more than one node (Tarjan).
pub(crate) fn cycles(edges: &Edges) -> Vec<Vec<String>> {
    let nodes: BTreeSet<&str> = edges.keys().flat_map(|(a, b)| [a.as_str(), b.as_str()]).collect();
    let nodes: Vec<&str> = nodes.into_iter().collect();
    let at = |n: &str| nodes.binary_search(&n).unwrap_or(0);
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (a, b) in edges.keys() {
        next[at(a)].push(at(b));
    }
    let mut tarjan = Tarjan { next, index: vec![None; nodes.len()], low: vec![0; nodes.len()], ..Tarjan::default() };
    for n in 0..nodes.len() {
        if tarjan.index[n].is_none() {
            tarjan.visit(n);
        }
    }
    let mut out: Vec<Vec<String>> = tarjan
        .components
        .into_iter()
        .filter(|c| c.len() > 1)
        .map(|c| {
            let mut names: Vec<String> = c.into_iter().map(|n| nodes[n].to_owned()).collect();
            names.sort();
            names
        })
        .collect();
    out.sort();
    out
}

#[derive(Default)]
struct Tarjan {
    next: Vec<Vec<usize>>,
    index: Vec<Option<usize>>,
    low: Vec<usize>,
    stack: Vec<usize>,
    on_stack: BTreeSet<usize>,
    counter: usize,
    components: Vec<Vec<usize>>,
}

impl Tarjan {
    fn visit(&mut self, n: usize) {
        self.index[n] = Some(self.counter);
        self.low[n] = self.counter;
        self.counter += 1;
        self.stack.push(n);
        self.on_stack.insert(n);
        for i in 0..self.next[n].len() {
            let m = self.next[n][i];
            match self.index[m] {
                None => {
                    self.visit(m);
                    self.low[n] = self.low[n].min(self.low[m]);
                }
                Some(ix) if self.on_stack.contains(&m) => self.low[n] = self.low[n].min(ix),
                Some(_) => {}
            }
        }
        if Some(self.low[n]) == self.index[n] {
            let mut component = Vec::new();
            while let Some(m) = self.stack.pop() {
                self.on_stack.remove(&m);
                component.push(m);
                if m == n {
                    break;
                }
            }
            self.components.push(component);
        }
    }
}
