//! filemar-timing: the timing harness of the architecture migration's list steps (M7). It builds synthetic listings
//! in memory (no GUI, no disk) and times the list's hot paths and the views' table builds as the median of repeated
//! runs, at 10k, 100k and 1M items.
//!
//! Usage (release build, inside `scripts/sandbox.sh`):
//!   filemar-timing run [--sizes 10000,100000,1000000] [--only <text>] [--out <file.tsv>]
//!   filemar-timing compare --before <a.tsv>... --after <b.tsv>... [--limit <percent>] [--total] [--floor <ms>]
//! `--only a,b` runs the cases whose name contains one of the parts. `compare` fails (exit 1) when a case is more than
//! `--limit` percent (default 5) slower after than before; with `--total` (against the start of the migration, M7h0)
//! the limit is 10 %, and 5 % for the cases of the performance targets (first rows, sort, filter keystroke, watcher
//! batch). A case under `--floor` ms before (default 0.1) is reported but never fails. With as many files on both
//! sides, file k of each side is a pair run one after the other (before and after alternating, ABBA), and a case's
//! change is the median of its pairs' ratios: the machine's drift over the rounds (boost, temperature, other load)
//! cancels out. Otherwise it compares each side's median.

mod args;
mod compare;
mod data;
mod list;
mod measure;
mod reader;
#[cfg(feature = "shown")]
mod shown;
mod views;

use args::option;
use measure::{Bench, to_markdown, to_tsv};
use std::process::ExitCode;

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const SIZES: [usize; 3] = [10_000, 100_000, 1_000_000];
const SEED: u64 = 42;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("run") => run(&args[1..]).map(|()| true),
        Some("compare") => compare::run(&args[1..]),
        _ => Err("usage: filemar-timing run [--sizes a,b,..] [--only <text>] [--out <file>] | \
                  compare --before <file>.. --after <file>.. [--limit <percent>] [--total] [--floor <ms>]"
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

fn run(args: &[String]) -> Result<(), String> {
    let sizes: Vec<usize> = match option(args, "--sizes") {
        Some(list) => list
            .split(',')
            .map(|s| s.trim().parse().map_err(|_| format!("not a size: {s}")))
            .collect::<Result<_, _>>()?,
        None => SIZES.to_vec(),
    };
    let mut bench = Bench::new(option(args, "--only"));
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
