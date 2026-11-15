//! What the plugin's thread and the search thread share: the host, the last result, whether a search runs; the
//! settings and the texts (translated, sizes as filemar shows them).

use crate::saved::Saved;
use crate::scan::Options;
use crate::scan::pattern::Patterns;
use filemar_plugin_api::{Address, Control, ControlKind, Host};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Setting ids.
const MIN_SIZE: &str = "min-size";
const HIDDEN: &str = "hidden";
const SKIP: &str = "skip";

pub struct Shared {
    pub host: Host,
    saved: Mutex<Option<Saved>>,
    /// A search runs.
    pub running: AtomicBool,
    /// The job of the running search (0: none) and whether the user cancelled it.
    job: AtomicU64,
    cancelled: AtomicBool,
    /// The plugin unloads: the search stops.
    pub stop: AtomicBool,
    /// A look at the result's files runs (`view::check_later`), and its thread (the last one, to be joined).
    pub checking: AtomicBool,
    checker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Shared {
    pub fn new(host: Host) -> Shared {
        let saved = Saved::load(&result_file(&host));
        Shared {
            host,
            saved: Mutex::new(saved),
            running: AtomicBool::new(false),
            job: AtomicU64::new(0),
            cancelled: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            checking: AtomicBool::new(false),
            checker: Mutex::default(),
        }
    }

    pub fn checker(&self) -> MutexGuard<'_, Option<std::thread::JoinHandle<()>>> {
        self.checker.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn saved(&self) -> MutexGuard<'_, Option<Saved>> {
        self.saved.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the result to the storage folder; a failure only costs it after a restart.
    pub fn store(&self, saved: &Saved) {
        if let Err(e) = saved.save(&result_file(&self.host)) {
            self.host.warn(&format!("cannot save the result: {e}"));
        }
    }

    /// The path of the root of the result.
    pub fn folder(&self) -> String {
        self.host.node_path(&Address::root(crate::view::ROOT)).unwrap_or_default()
    }

    /// The search runs as the job `job`; 0: it ended.
    pub fn set_job(&self, job: u64) {
        self.cancelled.store(false, Ordering::Release);
        self.job.store(job, Ordering::Release);
    }

    /// The user cancelled the job `job`.
    pub fn cancel(&self, job: u64) {
        if job != 0 && self.job.load(Ordering::Acquire) == job {
            self.cancelled.store(true, Ordering::Release);
        }
    }

    /// The user cancelled the search.
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// `text` translated, its `{}` replaced by `args` in turn.
    pub fn text(&self, text: &str, args: &[&str]) -> String {
        let mut out = self.host.translate(text);
        for arg in args {
            out = out.replacen("{}", arg, 1);
        }
        out
    }

    /// `one` for a single thing (its `{}` get `args`), else `many` (its first `{}` gets `n`, the others `args`).
    pub fn count(&self, n: usize, one: &str, many: &str, args: &[&str]) -> String {
        if n == 1 {
            return self.text(one, args);
        }
        let n = self.number(n as u64);
        let mut all = vec![n.as_str()];
        all.extend_from_slice(args);
        self.text(many, &all)
    }

    fn german(&self) -> bool {
        self.host.language() == "de"
    }

    /// A count with thousands separators ("12,345" / "12.345").
    pub fn number(&self, n: u64) -> String {
        thousands(n, if self.german() { '.' } else { ',' })
    }

    /// A size as filemar shows it ("512 bytes", "1.25 KB", "12.5 MB").
    pub fn size(&self, bytes: u64) -> String {
        size_text(bytes, self.german(), &self.host.translate("bytes"))
    }

    pub fn register_settings(&self) -> Result<(), filemar_plugin_api::Error> {
        let host = &self.host;
        host.define_setting(&Control {
            id: MIN_SIZE,
            kind: ControlKind::Number { range: Some((0.0, 1_000_000_000.0)) },
            label: "Smallest file size (KB)",
            hint: "Smaller files are not compared; empty files never are",
            value: "0",
            ..Control::default()
        })?;
        host.define_setting(&Control {
            id: HIDDEN,
            kind: ControlKind::Check,
            label: "Include hidden files and folders",
            value: "false",
            ..Control::default()
        })?;
        host.define_setting(&Control {
            id: SKIP,
            kind: ControlKind::Text,
            label: "Skip these names",
            hint: "Files and folders to leave out, separated by ;  – * and ? are wildcards (node_modules;*.tmp)",
            ..Control::default()
        })
    }

    /// The settings as search options.
    pub fn options(&self) -> Options {
        let host = &self.host;
        let kb = host.setting(MIN_SIZE).ok().and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
        Options {
            min_size: (kb.max(0.0) * 1024.0) as u64,
            hidden: host.setting_bool(HIDDEN),
            skip: Patterns::parse(&host.setting(SKIP).unwrap_or_default()),
        }
    }
}

fn result_file(host: &Host) -> PathBuf {
    host.storage_dir().join("result.txt")
}

fn thousands(n: u64, sep: char) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

/// filemar's short size: 1024-based units, 2 decimals below 10, 1 below 100, trailing zeros dropped.
fn size_text(bytes: u64, german: bool, bytes_word: &str) -> String {
    const UNITS: [&str; 6] = ["bytes", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} {bytes_word}");
    }
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    let decimals = if v < 10.0 {
        2
    } else if v < 100.0 {
        1
    } else {
        0
    };
    let mut out = format!("{v:.decimals$}");
    if decimals > 0 {
        out.truncate(out.trim_end_matches('0').trim_end_matches('.').len());
    }
    if german {
        out = out.replace('.', ",");
    }
    format!("{out} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_numbers_read_like_filemar() {
        assert_eq!(size_text(512, false, "bytes"), "512 bytes");
        assert_eq!(size_text(1280, false, "bytes"), "1.25 KB");
        assert_eq!(size_text(1024, false, "bytes"), "1 KB");
        assert_eq!(size_text(12_900_000, true, "Bytes"), "12,3 MB");
        assert_eq!(size_text(500 << 30, false, "bytes"), "500 GB");
        assert_eq!(thousands(1_234_567, ','), "1,234,567");
        assert_eq!(thousands(999, '.'), "999");
    }
}
