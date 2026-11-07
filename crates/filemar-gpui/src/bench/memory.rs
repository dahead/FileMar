//! Memory lines of the self-test and the 100 MB budget (`PLAN.md` phase 17): the process' private memory (Linux
//! `RssAnon`, Windows private working set, [`Platform::private_memory`]) must stay at or below [`BUDGET_MB`]; the
//! full working set / RSS (which includes the mapped GPU driver libraries) is logged next to it. A failed budget is
//! reported, it does not stop the other measurements.

use filemar_core::settings::Settings;
use filemar_platform::Platform;
use std::fmt::Write as _;

/// The memory budget of one filemar instance with minimal settings, in MB.
pub const BUDGET_MB: f64 = 100.0;

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// The largest private memory seen and whether it stayed within the budget.
#[derive(Default)]
pub struct Budget {
    max_mb: f64,
    measured: bool,
}

impl Budget {
    /// Logs the working set / RSS (with its peak) and the private memory against the budget, as `what`.
    pub fn log(&mut self, out: &mut String, platform: &dyn Platform, settings: &Settings, what: &str) {
        let rss = platform.memory_usage();
        if let Some((now, peak)) = rss {
            let _ = writeln!(out, "{what:<44} {:7.1} MB   (peak {:.1} MB)", mb(now), mb(peak));
        }
        let Some(private) = platform.private_memory() else {
            let _ = writeln!(out, "{:<44} not available here", what.replacen("Memory", "Private memory", 1));
            return;
        };
        let private = mb(private);
        self.max_mb = self.max_mb.max(private);
        self.measured = true;
        let verdict = if private <= BUDGET_MB { "OK" } else { "FAILED" };
        let rss = rss.map_or(String::new(), |(now, _)| format!(", RSS {:.1} MB", mb(now)));
        let _ = writeln!(
            out,
            "{:<44} {private:7.1} MB   {verdict} (budget {BUDGET_MB:.0} MB{rss}; {})",
            what.replacen("Memory", "Private memory", 1),
            minimal(settings)
        );
    }

    /// The summary line at the end of the run.
    pub fn summary(&self, out: &mut String) {
        if !self.measured {
            return;
        }
        let (mark, cmp) = if self.max_mb <= BUDGET_MB { ("OK    ", "<=") } else { ("FAILED", ">") };
        let _ =
            writeln!(out, "{mark} Memory budget: private memory at most {:.1} MB {cmp} {BUDGET_MB:.0} MB", self.max_mb);
    }
}

/// Whether the budget's "minimal settings" apply (no thumbnails, reduced motion).
fn minimal(s: &Settings) -> String {
    let on = |b: bool| if b { "on" } else { "off" };
    format!("thumbnails {}, reduce motion {:?}", on(s.show_thumbnails), s.reduce_motion)
}
