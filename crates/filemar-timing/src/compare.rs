//! `compare`: the change of each case between two sides of runs, paired round by round when both have as many runs.

use crate::args::{option, values};
use crate::measure::{Sample, from_tsv, ms, size_label};

/// The limit of a step against the one before it, in percent.
const STEP_LIMIT: f64 = 5.0;
/// `--total`: the limit against the start of the migration, and the stricter one of the target cases.
const TOTAL_LIMIT: f64 = 10.0;
const TOTAL_TARGET_LIMIT: f64 = 5.0;
/// Cases of the performance targets (first rows: the listing and its shown order; sort; filter keystroke; watcher
/// batch), matched as name prefixes.
const TARGET_CASES: [&str; 5] = ["listing build", "shown order", "sort ", "filter keystroke", "watcher batch"];
/// Cases faster than this before (ms) are reported, but never fail: at a few microseconds, code layout alone moves
/// them by more than the limits.
const FLOOR_MS: f64 = 0.1;

/// The runs of one side, in the order given (round by round).
fn side(files: &[&str]) -> Result<Vec<Vec<Sample>>, String> {
    if files.is_empty() {
        return Err("compare needs files for --before and --after".to_owned());
    }
    files
        .iter()
        .map(|file| from_tsv(&std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?))
        .collect()
}

/// The median of `values` (sorted here).
fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// One case's value in each run (`None` where a run lacks it).
fn of_case(runs: &[Vec<Sample>], case: &str, size: usize) -> Vec<Option<f64>> {
    runs.iter().map(|run| run.iter().find(|o| o.case == case && o.size == size).map(|o| o.median_ms)).collect()
}

fn parse_f64(args: &[String], name: &str, default: f64) -> Result<f64, String> {
    match option(args, name) {
        Some(v) => v.parse::<f64>().map_err(|_| format!("not a number for {name}: {v}")),
        None => Ok(default),
    }
}

/// Whether every case stayed within its limit (`Ok(false)`: one did not).
pub(crate) fn run(args: &[String]) -> Result<bool, String> {
    let before = side(&values(args, "--before"))?;
    let after = side(&values(args, "--after"))?;
    let total = args.iter().any(|a| a == "--total");
    let limit = parse_f64(args, "--limit", if total { TOTAL_LIMIT } else { STEP_LIMIT })?;
    let floor = parse_f64(args, "--floor", FLOOR_MS)?;
    let limit_of = |case: &str| {
        if total && TARGET_CASES.iter().any(|t| case.starts_with(t)) { limit.min(TOTAL_TARGET_LIMIT) } else { limit }
    };
    // As many runs on both sides: run k of each side are a pair taken one after the other, and the change is the
    // median of the pairs' ratios, so a machine that gets slower or faster over the rounds does not count.
    let paired = before.len() == after.len();
    println!("| case | size | before | after | change |\n|---|---:|---:|---:|---:|");
    let (mut slower, mut small) = (Vec::new(), Vec::new());
    for b in &before[0] {
        let (bs, as_) = (of_case(&before, &b.case, b.size), of_case(&after, &b.case, b.size));
        let (mut bv, mut av): (Vec<f64>, Vec<f64>) =
            (bs.iter().flatten().copied().collect(), as_.iter().flatten().copied().collect());
        if av.is_empty() {
            println!("| {} | {} | {} | – | missing |", b.case, size_label(b.size), ms(median(&mut bv)));
            slower.push(format!("{} {} missing after", b.case, size_label(b.size)));
            continue;
        }
        let (bm, am) = (median(&mut bv), median(&mut av));
        let mut ratios: Vec<f64> = bs.iter().zip(&as_).filter_map(|(b, a)| Some(a.as_ref()? / b.as_ref()?)).collect();
        let change = if paired && !ratios.is_empty() { median(&mut ratios) - 1.0 } else { am / bm - 1.0 } * 100.0;
        let over = change > limit_of(&b.case);
        let label = format!("{} {} {change:+.1} %", b.case, size_label(b.size));
        let mark = match (over, bm < floor) {
            (true, true) => {
                small.push(label);
                " slower, under the floor"
            }
            (true, false) => {
                slower.push(label);
                " **slower**"
            }
            (false, _) => "",
        };
        println!("| {} | {} | {} | {} | {change:+.1} %{mark} |", b.case, size_label(b.size), ms(bm), ms(am));
    }
    for a in after[0].iter().filter(|a| !before[0].iter().any(|b| b.case == a.case && b.size == a.size)) {
        println!("| {} | {} | – | {} | not before |", a.case, size_label(a.size), ms(a.median_ms));
    }
    if !small.is_empty() {
        println!("\nover the limit, but under {floor} ms before (not failing): {}", small.join("; "));
    }
    let limits =
        if total { format!("{limit} % ({TOTAL_TARGET_LIMIT} % for the target cases)") } else { format!("{limit} %") };
    if slower.is_empty() {
        println!("\nno case over its limit of {limits}");
        Ok(true)
    } else {
        println!("\nover the limit of {limits}: {}", slower.join("; "));
        Ok(false)
    }
}
