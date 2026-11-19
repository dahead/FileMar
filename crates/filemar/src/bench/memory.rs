//! Memory lines of the self-test and the 100 MB budget (`PLAN.md` phase 17). The budget is filemar's own memory,
//! not the GPU driver's (user decision, 2026-11-07): what filemar's allocator holds ([`crate::allocator::own_memory`],
//! all Rust code including GPUI) must stay at or below [`BUDGET_MB`]. Logged next to it: the working set / RSS (with
//! the mapped libraries) and the private memory (Linux `RssAnon`, Windows private working set – the GPU driver's
//! and the C libraries' allocations included). Without a figure for the allocator the private memory is checked. A
//! failed budget is reported, it does not stop the other measurements.

use filemar_core::settings::Settings;
use filemar_platform::Platform;
use std::fmt::Write as _;

/// The memory budget of one filemar instance with minimal settings, in MB.
pub const BUDGET_MB: f64 = 100.0;

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// The largest checked figure seen and whether it stayed within the budget.
#[derive(Default)]
pub struct Budget {
    max_mb: f64,
    measured: bool,
}

impl Budget {
    /// Logs the working set / RSS (with its peak), the private memory and filemar's own memory against the budget,
    /// as `what` ("Memory after start", …).
    /// Returns the checked figure in MB.
    pub fn log(&mut self, out: &mut String, platform: &dyn Platform, settings: &Settings, what: &str) -> Option<f64> {
        // What an idle filemar holds: the memory freed by the work just measured goes back first, as it does after
        // a pause (`allocator::activity`). The time is the UI thread's cost of that release.
        let t0 = std::time::Instant::now();
        crate::allocator::release_free_memory();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let release_what = what.replacen("Memory", "Freed memory given back", 1);
        let _ = writeln!(out, "{release_what:<44} {ms:7.1} ms");
        if let Some((now, peak)) = platform.memory_usage() {
            let _ = writeln!(out, "{what:<44} {:7.1} MB   (peak {:.1} MB)", mb(now), mb(peak));
        }
        let private_what = what.replacen("Memory", "Private memory", 1);
        let private = platform.private_memory().map(mb);
        let checked = match (crate::allocator::own_memory(platform).map(mb), private) {
            (Some(own), private) => {
                if let Some(private) = private {
                    let _ = writeln!(out, "{private_what:<44} {private:7.1} MB   (GPU driver included)");
                }
                Some((what.replacen("Memory", "Own memory", 1), own))
            }
            (None, Some(private)) => Some((private_what, private)),
            (None, None) => {
                let _ = writeln!(out, "{private_what:<44} not available here");
                None
            }
        };
        let (label, value) = checked?;
        {
            self.max_mb = self.max_mb.max(value);
            self.measured = true;
            let verdict = if value <= BUDGET_MB { "OK" } else { "FAILED" };
            let _ = writeln!(
                out,
                "{label:<44} {value:7.1} MB   {verdict} (budget {BUDGET_MB:.0} MB; {})",
                minimal(settings)
            );
        }
        Some(value)
    }

    /// The summary line at the end of the run.
    pub fn summary(&self, out: &mut String) {
        if !self.measured {
            return;
        }
        let (mark, cmp) = if self.max_mb <= BUDGET_MB { ("OK    ", "<=") } else { ("FAILED", ">") };
        let _ = writeln!(out, "{mark} Memory budget: own memory at most {:.1} MB {cmp} {BUDGET_MB:.0} MB", self.max_mb);
    }
}

/// Most own memory a round may add on average after the first one, in MB: more is a leak, not noise.
const ROUND_GROWTH_MB: f64 = 1.0;

/// `FILEMAR_BENCH_ROUNDS=<n>`: the selected groups run `n` times in one process, the extra tabs closed after each
/// round, and own memory must stay flat. The first round fills the caches, so growth counts from the second.
pub struct Rounds {
    pub total: usize,
    /// The checked figure after each finished round.
    figures: Vec<f64>,
}

impl Rounds {
    pub fn from_env() -> Self {
        let total = std::env::var("FILEMAR_BENCH_ROUNDS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1);
        Self { total: total.max(1), figures: Vec::new() }
    }

    /// The round now running, from 1.
    pub fn current(&self) -> usize {
        self.figures.len() + 1
    }

    pub fn is_last(&self) -> bool {
        self.current() >= self.total
    }

    pub fn finished(&mut self, figure: Option<f64>) {
        self.figures.push(figure.unwrap_or(f64::NAN));
    }

    /// The verdict line, with at least three rounds measured.
    pub fn summary(&self, out: &mut String) {
        let n = self.figures.len();
        if n < 3 || self.figures.iter().any(|f| f.is_nan()) {
            return;
        }
        let per_round = (self.figures[n - 1] - self.figures[1]) / (n - 2) as f64;
        let mark = if per_round <= ROUND_GROWTH_MB { "OK    " } else { "FAILED" };
        let all: Vec<String> = self.figures.iter().map(|f| format!("{f:.1}")).collect();
        let _ = writeln!(
            out,
            "{mark} Own memory flat over {n} rounds: {per_round:+.2} MB per round after the first (at most \
             {ROUND_GROWTH_MB:.1}; {} MB)",
            all.join(", ")
        );
    }
}

/// Whether the budget's "minimal settings" apply (no thumbnails, reduced motion).
fn minimal(s: &Settings) -> String {
    let on = |b: bool| if b { "on" } else { "off" };
    format!("thumbnails {}, reduce motion {:?}", on(s.show_thumbnails), s.reduce_motion)
}
