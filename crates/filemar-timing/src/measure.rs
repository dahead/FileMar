//! Timing a case: fresh input each run (made outside the clock), one run not counted, then runs until enough samples
//! are in; the case's number is the median.

use std::time::{Duration, Instant};

/// Runs per case: at least `MIN_RUNS`; more while the timed runs took less than `BUDGET` in all and the case less
/// than `WALL` with its inputs, up to `MAX_RUNS`.
const MIN_RUNS: usize = 7;
const MAX_RUNS: usize = 201;
const BUDGET: Duration = Duration::from_millis(500);
const WALL: Duration = Duration::from_secs(4);

/// One case's result at one size.
pub(crate) struct Sample {
    pub(crate) case: String,
    pub(crate) size: usize,
    pub(crate) median_ms: f64,
    pub(crate) runs: usize,
}

pub(crate) struct Bench {
    samples: Vec<Sample>,
    /// Only the cases whose name contains one of these (`--only a,b`); empty: every case.
    only: Vec<String>,
}

impl Bench {
    pub(crate) fn new(only: Option<&str>) -> Bench {
        let only = only.map(|list| list.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect());
        Bench { samples: Vec::new(), only: only.unwrap_or_default() }
    }

    pub(crate) fn wants(&self, case: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|part| case.contains(part.as_str()))
    }

    /// Times `run` on an input made by `setup` before each run; what `run` returns is dropped after the clock.
    pub(crate) fn time<S, R>(
        &mut self,
        case: &str,
        size: usize,
        mut setup: impl FnMut() -> S,
        mut run: impl FnMut(S) -> R,
    ) {
        if !self.wants(case) {
            return;
        }
        drop(std::hint::black_box(run(setup())));
        let mut times: Vec<Duration> = Vec::new();
        let (start, mut timed) = (Instant::now(), Duration::ZERO);
        while times.len() < MIN_RUNS || (timed < BUDGET && start.elapsed() < WALL && times.len() < MAX_RUNS) {
            let input = std::hint::black_box(setup());
            let clock = Instant::now();
            let out = run(input);
            let took = clock.elapsed();
            drop(std::hint::black_box(out));
            timed += took;
            times.push(took);
        }
        times.sort_unstable();
        let mid = times.len() / 2;
        let median = if times.len() % 2 == 1 { times[mid] } else { (times[mid - 1] + times[mid]) / 2 };
        let median_ms = median.as_secs_f64() * 1e3;
        println!("{case:<34} {:>9} {median_ms:>12.4} ms  ({} runs)", size_label(size), times.len());
        self.samples.push(Sample { case: case.to_owned(), size, median_ms, runs: times.len() });
    }

    pub(crate) fn into_samples(self) -> Vec<Sample> {
        self.samples
    }
}

/// `10k`, `100k`, `1M`.
pub(crate) fn size_label(size: usize) -> String {
    if size >= 1_000_000 && size.is_multiple_of(1_000_000) {
        format!("{}M", size / 1_000_000)
    } else if size >= 1_000 && size.is_multiple_of(1_000) {
        format!("{}k", size / 1_000)
    } else {
        size.to_string()
    }
}

/// The samples as tab-separated lines: case, size, median in ms, runs.
pub(crate) fn to_tsv(samples: &[Sample]) -> String {
    samples.iter().map(|s| format!("{}\t{}\t{:.6}\t{}\n", s.case, s.size, s.median_ms, s.runs)).collect()
}

/// Lines written by [`to_tsv`].
pub(crate) fn from_tsv(text: &str) -> Result<Vec<Sample>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            let bad = || format!("not a timing line: {line}");
            let [case, size, median, runs] = f[..] else { return Err(bad()) };
            Ok(Sample {
                case: case.to_owned(),
                size: size.parse().map_err(|_| bad())?,
                median_ms: median.parse().map_err(|_| bad())?,
                runs: runs.parse().map_err(|_| bad())?,
            })
        })
        .collect()
}

/// The samples as the Markdown table of the architecture document: one row per case, one column per size.
pub(crate) fn to_markdown(samples: &[Sample], sizes: &[usize]) -> String {
    let mut out = String::from("| case |");
    for &size in sizes {
        out.push_str(&format!(" {} |", size_label(size)));
    }
    out.push_str("\n|---|");
    out.push_str(&"---:|".repeat(sizes.len()));
    out.push('\n');
    let mut cases: Vec<&str> = Vec::new();
    for s in samples {
        if !cases.contains(&s.case.as_str()) {
            cases.push(&s.case);
        }
    }
    for case in cases {
        out.push_str(&format!("| {case} |"));
        for &size in sizes {
            match samples.iter().find(|s| s.case == case && s.size == size) {
                Some(s) => out.push_str(&format!(" {} |", ms(s.median_ms))),
                None => out.push_str(" – |"),
            }
        }
        out.push('\n');
    }
    out
}

/// Milliseconds with three significant digits at least.
pub(crate) fn ms(v: f64) -> String {
    if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else if v >= 1.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}
