//! Synthetic folder contents: names, metadata and watcher changes, the same for a seed on every run and machine.

use filemar_fs::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, Change, ItemIx, ItemMeta, Listing};
use std::fmt::Write;

/// The clock of every synthetic date (2026-09-21): runs do not depend on the day they are made.
pub(crate) const NOW: i64 = 1_790_000_000;
const DAY: i64 = 86_400;
/// Dates spread over ten years, half of them around one of a few busy days.
const SPAN_DAYS: u64 = 3_650;
const BUSY_DAYS: u64 = 40;

const WORDS: [&str; 24] = [
    "report",
    "invoice",
    "IMG",
    "DSC",
    "notes",
    "backup",
    "project",
    "draft",
    "final",
    "photo",
    "scan",
    "Screenshot",
    "budget",
    "letter",
    "song",
    "video",
    "data",
    "export",
    "archive",
    "readme",
    "config",
    "design",
    "Meeting",
    "holiday",
];
const EXTENSIONS: [&str; 20] = [
    "jpg", "png", "pdf", "txt", "docx", "xlsx", "mp3", "mp4", "mkv", "zip", "7z", "rs", "md", "json", "log", "csv",
    "JPG", "html", "iso", "svg",
];

/// xorshift64*: small, fast and the same everywhere.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub(crate) fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    pub(crate) fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len() as u64) as usize]
    }
}

/// Item `k`'s name (into `name`, replaced) and metadata: 8 % folders, 3 % hidden, names of words and numbers (unique
/// by `k`, numbers for the natural order), 20 extensions, sizes from bytes to gigabytes, dates over ten years.
pub(crate) fn item(rng: &mut Rng, k: u64, folder_share: u64, name: &mut String) -> ItemMeta {
    name.clear();
    let hidden = rng.chance(3);
    if hidden {
        name.push('.');
    }
    let word = rng.pick(&WORDS);
    let _ = match rng.below(4) {
        0 => write!(name, "{word}_{k}"),
        1 => write!(name, "{word} ({k})"),
        2 => write!(name, "{word}-{}-{:02}-{k}", 2015 + rng.below(12), 1 + rng.below(12)),
        _ => write!(name, "{word}{k:06}"),
    };
    let mut attrs = if hidden { ATTR_HIDDEN } else { 0 };
    let size = if rng.chance(folder_share) {
        attrs |= ATTR_DIRECTORY;
        0
    } else {
        name.push('.');
        name.push_str(rng.pick(&EXTENSIONS));
        (1u64 << rng.below(32)) + rng.below(1024)
    };
    let day = if rng.chance(50) { rng.below(BUSY_DAYS) * 89 % SPAN_DAYS } else { rng.below(SPAN_DAYS) };
    let modified = NOW - day as i64 * DAY - rng.below(DAY as u64) as i64;
    ItemMeta {
        attrs,
        size,
        modified,
        created: modified - rng.below(400 * DAY as u64) as i64,
        accessed: modified + rng.below(30 * DAY as u64) as i64,
        changed: modified,
        ..ItemMeta::default()
    }
}

/// `n` items as a folder reader hands them out: name and metadata each.
pub(crate) fn entries(n: usize, seed: u64) -> Vec<(String, ItemMeta)> {
    let mut rng = Rng::new(seed);
    let mut name = String::new();
    (0..n as u64)
        .map(|k| {
            let meta = item(&mut rng, k, 8, &mut name);
            (name.clone(), meta)
        })
        .collect()
}

/// A listing of `entries`, built as the folder reader builds one.
pub(crate) fn listing(entries: &[(String, ItemMeta)]) -> Listing {
    let mut l = Listing::with_capacity(entries.len());
    for (name, meta) in entries {
        l.push_str(name, *meta);
    }
    l
}

/// A watcher batch of `count` changes to `l`: a third new items, a third changed ones (size and date), a third
/// removed ones.
pub(crate) fn changes(l: &Listing, count: usize, seed: u64) -> Vec<Change> {
    let mut rng = Rng::new(seed);
    let mut name = String::new();
    let len = l.len() as u64;
    (0..count)
        .map(|k| {
            let existing = ItemIx::new(rng.below(len) as u32);
            match k % 3 {
                0 => {
                    let meta = item(&mut rng, len + 1_000_000 + k as u64, 8, &mut name);
                    Change { name: name.clone().into(), meta: Some(meta) }
                }
                1 => {
                    let mut meta = l.meta(existing);
                    meta.size += 1 + rng.below(4096);
                    meta.modified = NOW - rng.below(DAY as u64) as i64;
                    Change { name: l.os_name(existing).to_owned(), meta: Some(meta) }
                }
                _ => Change { name: l.os_name(existing).to_owned(), meta: None },
            }
        })
        .collect()
}
