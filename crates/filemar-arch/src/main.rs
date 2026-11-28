//! `filemar-arch`: checks the workspace against the architecture rules (docs/architecture.md part C).
//!
//! ```text
//! cargo run -p filemar-arch -- check      # exit code 1 on a finding not in the baseline, above its count or in a
//!                                         # clean area; lists the baseline lines that can be lowered
//! cargo run -p filemar-arch -- baseline   # rewrites the baseline; refuses while a finding would raise it
//! cargo run -p filemar-arch -- baseline --accept "<reason>"   # takes re-keyed findings (a type moved, a rule
//!                                         # keys differently): refuses if any kind's total count rises; logs the use
//!                                         # in docs/architecture.md (date, reason, totals, commit)
//! cargo run -p filemar-arch -- report     # the measurements: per crate, the cycles, the largest types
//! ```
//!
//! Rules: `crates/filemar-arch/rules.txt`; baseline: `crates/filemar-arch/baseline.txt`. Everything goes to stdout.

mod accept;
mod baseline;
mod checks;
mod facts;
mod graph;
mod model;
mod report;
mod rules;
mod source;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let command = std::env::args().nth(1).unwrap_or_default();
    let tool = Path::new(env!("CARGO_MANIFEST_DIR"));
    let result = match command.as_str() {
        "check" => check(tool),
        "baseline" => match std::env::args().nth(2).as_deref() {
            None => write_baseline(tool, None),
            Some("--accept") => match std::env::args().nth(3).filter(|r| !r.trim().is_empty()) {
                Some(reason) => write_baseline(tool, Some(&reason)),
                None => Err("baseline --accept needs a reason: baseline --accept \"<reason>\"".to_owned()),
            },
            Some(other) => Err(format!("unknown option `{other}`")),
        },
        "report" => load(tool).map(|(model, rules)| println!("{}", report::render(&model, &rules))).map(|()| true),
        _ => Err("usage: filemar-arch check | baseline [--accept \"<reason>\"] | report".to_owned()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            println!("filemar-arch: {e}");
            ExitCode::from(2)
        }
    }
}

fn load(tool: &Path) -> Result<(model::Model, rules::Rules), String> {
    let root: PathBuf = tool.join("../..");
    let rules = rules::parse(&read(&tool.join("rules.txt"))?)?;
    Ok((model::Model::build(source::load(&root)?), rules))
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn check(tool: &Path) -> Result<bool, String> {
    let (model, rules) = load(tool)?;
    let findings = checks::run(&model, &rules);
    let baseline = baseline::parse(&read(&tool.join("baseline.txt"))?)?;
    let compared = baseline::compare(&findings, &baseline, &rules);
    for line in &compared.lowered {
        println!("lower the baseline: {line}");
    }
    for line in &compared.failures {
        println!("FAIL {line}");
    }
    let total: usize = findings.iter().map(|f| f.count).sum();
    println!("filemar-arch: {} findings (weight {total}), {} failures", findings.len(), compared.failures.len());
    Ok(compared.failures.is_empty())
}

fn write_baseline(tool: &Path, accept: Option<&str>) -> Result<bool, String> {
    let (model, rules) = load(tool)?;
    let findings = checks::run(&model, &rules);
    let path = tool.join("baseline.txt");
    let old = if path.is_file() { Some(baseline::parse(&read(&path)?)?) } else { None };
    let mut changed = Vec::new();
    match (&old, accept) {
        (Some(old), None) => {
            let compared = baseline::compare(&findings, old, &rules);
            if !compared.failures.is_empty() {
                compared.failures.iter().for_each(|l| println!("FAIL {l}"));
                return Err("the baseline is never raised: fix these findings first".to_owned());
            }
        }
        (Some(old), Some(_)) => match accept::guard(old, &findings) {
            Ok(c) => changed = c,
            Err(raised) => {
                raised.iter().for_each(|l| println!("FAIL {l}"));
                return Err("--accept only re-keys: these totals would rise, fix the findings first".to_owned());
            }
        },
        (None, Some(_)) => return Err("--accept needs an existing baseline".to_owned()),
        (None, None) => {}
    }
    std::fs::write(&path, baseline::render(&findings)).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("filemar-arch: baseline written, {} lines", findings.len());
    if let Some(reason) = accept {
        accept::log(&tool.join("../../docs/architecture.md"), reason, &changed)?;
        changed.iter().for_each(|l| println!("accepted: {l}"));
        println!("filemar-arch: logged in docs/architecture.md; put the commit's hash in place of `pending`");
    }
    Ok(true)
}
