//! `filemar-arch`: checks the workspace against the architecture rules (docs/architecture.md part C).
//!
//! ```text
//! cargo run -p filemar-arch -- check      # exit code 1 on a finding not in the baseline, above its count or in a
//!                                         # clean area; lists the baseline lines that can be lowered
//! cargo run -p filemar-arch -- baseline   # rewrites the baseline; refuses while a finding would raise it
//! cargo run -p filemar-arch -- baseline --accept   # also takes new findings: only after a rules change (new
//!                                         # layers, limits), never to let a code change through
//! cargo run -p filemar-arch -- report     # the measurements: per crate, the cycles, the largest types
//! ```
//!
//! Rules: `crates/filemar-arch/rules.txt`; baseline: `crates/filemar-arch/baseline.txt`. Everything goes to stdout.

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
        "baseline" => write_baseline(tool, std::env::args().nth(2).as_deref() == Some("--accept")),
        "report" => load(tool).map(|(model, rules)| println!("{}", report::render(&model, &rules))).map(|()| true),
        _ => Err("usage: filemar-arch check | baseline [--accept] | report".to_owned()),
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

fn write_baseline(tool: &Path, accept: bool) -> Result<bool, String> {
    let (model, rules) = load(tool)?;
    let findings = checks::run(&model, &rules);
    let path = tool.join("baseline.txt");
    if path.is_file() && !accept {
        let compared = baseline::compare(&findings, &baseline::parse(&read(&path)?)?, &rules);
        if !compared.failures.is_empty() {
            compared.failures.iter().for_each(|l| println!("FAIL {l}"));
            return Err("the baseline is never raised: fix these findings first".to_owned());
        }
    }
    std::fs::write(&path, baseline::render(&findings)).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("filemar-arch: baseline written, {} lines", findings.len());
    Ok(true)
}
