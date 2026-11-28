//! filemar-timing: the timing harness of the architecture migration's list steps (M7). It builds synthetic listings
//! in memory (no GUI, no disk) and times the list's hot paths and the views' table builds as the median of repeated
//! runs, at 10k, 100k and 1M items.
//!
//! Usage (release build, inside `scripts/sandbox.sh`):
//!   filemar-timing run [--sizes 10000,100000,1000000] [--only <text>] [--out <file.tsv>]
//!   filemar-timing compare --before <a.tsv>... --after <b.tsv>... [--limit <percent>]
//! `compare` fails (exit 1) when a case is more than `--limit` percent (default 5) slower after than before. With as
//! many files on both sides, file k of each side is a pair run one after the other (before and after alternating,
//! ABBA), and a case's change is the median of its pairs' ratios: the machine's drift over the rounds (boost,
//! temperature, other load) cancels out. Otherwise it compares each side's median.

mod data;
mod list;
mod measure;
mod reader;
mod views;

use measure::{Bench, Sample, from_tsv, ms, size_label, to_markdown, to_tsv};
use std::process::ExitCode;

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const SIZES: [usize; 3] = [10_000, 100_000, 1_000_000];
const SEED: u64 = 42;
const LIMIT_PERCENT: f64 = 5.0;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("run") => run(&args[1..]).map(|()| true),
        Some("compare") => compare(&args[1..]),
        _ => Err("usage: filemar-timing run [--sizes a,b,..] [--only <text>] [--out <file>] | \
                  compare --before <file>.. --after <file>.. [--limit <percent>]"
            .to_owned()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            println!("filemar-timing: {e}");
            ExitCode::from(2)
        }
    }
}

/// The value after option `name`, if given.
fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// The values after option `name` up to the next option.
fn values<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    let Some(start) = args.iter().position(|a| a == name) else { return Vec::new() };
    args[start + 1..].iter().take_while(|a| !a.starts_with("--")).map(String::as_str).collect()
}

fn run(args: &[String]) -> Result<(), String> {
    let sizes: Vec<usize> = match option(args, "--sizes") {
        Some(list) => list
            .split(',')
            .map(|s| s.trim().parse().map_err(|_| format!("not a size: {s}")))
            .collect::<Result<_, _>>()?,
        None => SIZES.to_vec(),
    };
    let mut bench = Bench::new(option(args, "--only").map(str::to_owned));
    for &size in &sizes {
        let entries = data::entries(size, SEED);
        let listing = data::listing(&entries);
        list::run(&mut bench, &entries, &listing);
        views::run(&mut bench, &listing);
    }
    let samples = bench.into_samples();
    if let Some(out) = option(args, "--out") {
        std::fs::write(out, to_tsv(&samples)).map_err(|e| format!("cannot write {out}: {e}"))?;
    }
    println!("\n{}", to_markdown(&samples, &sizes));
    Ok(())
}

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

fn compare(args: &[String]) -> Result<bool, String> {
    let before = side(&values(args, "--before"))?;
    let after = side(&values(args, "--after"))?;
    let limit = match option(args, "--limit") {
        Some(v) => v.parse::<f64>().map_err(|_| format!("not a percent: {v}"))?,
        None => LIMIT_PERCENT,
    };
    // As many runs on both sides: run k of each side are a pair taken one after the other, and the change is the
    // median of the pairs' ratios, so a machine that gets slower or faster over the rounds does not count.
    let paired = before.len() == after.len();
    println!("| case | size | before | after | change |\n|---|---:|---:|---:|---:|");
    let mut slower = Vec::new();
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
        let mark = if change > limit { " **slower**" } else { "" };
        println!("| {} | {} | {} | {} | {change:+.1} %{mark} |", b.case, size_label(b.size), ms(bm), ms(am));
        if change > limit {
            slower.push(format!("{} {} {change:+.1} %", b.case, size_label(b.size)));
        }
    }
    if slower.is_empty() {
        println!("\nno case more than {limit} % slower");
        Ok(true)
    } else {
        println!("\nmore than {limit} % slower: {}", slower.join("; "));
        Ok(false)
    }
}
