//! The baseline (`crates/filemar-arch/baseline.txt`): one line per finding that existed when it was written,
//! `<kind> <key> <count>`. A finding not in it, above its count or in a clean area fails the check; a lower count
//! is reported so the baseline is lowered in the same commit.

use crate::checks::Finding;
use crate::rules::{Rules, within};
use std::collections::BTreeMap;

/// kind and key → count.
pub(crate) type Baseline = BTreeMap<(String, String), usize>;

pub(crate) fn parse(text: &str) -> Result<Baseline, String> {
    let mut out = Baseline::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#')) {
        let bad = || format!("baseline.txt:{}: cannot read `{line}`", n + 1);
        let (rest, count) = line.trim().rsplit_once(' ').ok_or_else(bad)?;
        let (kind, key) = rest.split_once(' ').ok_or_else(bad)?;
        out.insert((kind.to_owned(), key.to_owned()), count.parse().map_err(|_| bad())?);
    }
    Ok(out)
}

pub(crate) fn render(findings: &[Finding]) -> String {
    let mut out = String::from(
        "# filemar-arch baseline: <kind> <key> <count>. Written by `cargo run -p filemar-arch -- baseline`.\n",
    );
    for f in findings {
        out.push_str(&format!("{} {} {}\n", f.kind, f.key, f.count));
    }
    out
}

/// The comparison of the findings with the baseline.
#[derive(Default)]
pub(crate) struct Compared {
    /// Findings that fail: new, above the baseline, or in a clean area.
    pub(crate) failures: Vec<String>,
    /// Baseline lines whose count went down or that are gone.
    pub(crate) lowered: Vec<String>,
}

pub(crate) fn compare(findings: &[Finding], baseline: &Baseline, rules: &Rules) -> Compared {
    let mut out = Compared::default();
    let mut seen = std::collections::BTreeSet::new();
    for f in findings {
        let key = (f.kind.to_owned(), f.key.clone());
        let line = format!("{} {} {}  ({})", f.kind, f.key, f.count, f.at);
        if rules.clean.iter().any(|c| within(&f.area, c)) {
            out.failures.push(format!("{line}  in a clean area"));
        } else {
            match baseline.get(&key) {
                None => out.failures.push(format!("{line}  new")),
                Some(&b) if f.count > b => out.failures.push(format!("{line}  baseline {b}")),
                Some(&b) if f.count < b => out.lowered.push(format!("{} {}: {b} → {}", f.kind, f.key, f.count)),
                Some(_) => {}
            }
        }
        seen.insert(key);
    }
    for ((kind, key), count) in baseline {
        if !seen.contains(&(kind.clone(), key.clone())) {
            out.lowered.push(format!("{kind} {key}: {count} → gone"));
        }
    }
    for ((kind, key), _) in baseline.iter().filter(|_| !rules.clean.is_empty()) {
        if rules.clean.iter().any(|c| within(key.split(' ').next().unwrap_or(""), c)) {
            out.failures.push(format!("{kind} {key}  baseline line inside a clean area"));
        }
    }
    out
}
