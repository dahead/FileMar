//! Benchmarks for the hot paths of the file list (100,000 items; targets: sort < 15 ms, filter < 5 ms):
//! building a listing, sorting by every key, filtering per keystroke, incremental insert, rename preview.
//!
//! Run: `cargo bench -p filemar-core` (or `scripts/bench.ps1` / `bench.sh` to compare with the baseline).

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use filemar_core::listing::filter::{Filter, QuickFilter, filter_indices};
use filemar_core::listing::sort::{SortKey, SortOrder, insert_position, sorted_indices};
use filemar_core::listing::{ATTR_DIRECTORY, ItemMeta, Listing};
use filemar_core::naming::NameRules;
use filemar_core::paths::PathCase;
use filemar_core::rename::{FolderContext, RenameOptions, RenameSource, preview};
use std::hint::black_box;

const N: usize = 100_000;
const EXTENSIONS: [&str; 8] = ["txt", "pdf", "jpg", "rs", "docx", "zip", "log", "png"];

/// Deterministic names like the spike's test folder: "report_12_0345.pdf", 2 % folders.
fn names() -> Vec<(String, ItemMeta)> {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    (0..N)
        .map(|i| {
            let r = next();
            let dir = i % 50 == 0;
            let name = if dir {
                format!("Folder {}", r % 10_000)
            } else {
                format!("report_{}_{:04}.{}", r % 100, i, EXTENSIONS[(r >> 8) as usize % EXTENSIONS.len()])
            };
            let meta = ItemMeta {
                attrs: if dir { ATTR_DIRECTORY } else { 0 },
                size: (r >> 16) % 50_000_000,
                modified: 1_600_000_000 + (r >> 24) as i64 % 200_000_000,
                ..Default::default()
            };
            (name, meta)
        })
        .collect()
}

fn listing(names: &[(String, ItemMeta)]) -> Listing {
    let mut l = Listing::with_capacity(names.len());
    for (name, meta) in names {
        l.push_str(name, *meta);
    }
    l
}

fn bench(c: &mut Criterion) {
    let input = names();
    c.bench_function("build listing 100k", |b| b.iter(|| black_box(listing(&input))));

    let l = listing(&input);
    let mut sort = c.benchmark_group("sort 100k");
    for key in [SortKey::Name, SortKey::Modified, SortKey::Type, SortKey::Size] {
        sort.bench_with_input(BenchmarkId::from_parameter(format!("{key:?}")), &key, |b, &key| {
            b.iter(|| black_box(sorted_indices(&l, SortOrder { key, descending: false })))
        });
    }
    sort.finish();

    let order = sorted_indices(&l, SortOrder::default());
    let mut filter = c.benchmark_group("filter 100k");
    for text in ["r", "report_12", "*.pdf", "rep*_3?_*.txt", "no-such-name"] {
        let f = Filter::new(&l, text, &QuickFilter::default());
        filter.bench_with_input(BenchmarkId::from_parameter(text), &f, |b, f| {
            b.iter(|| black_box(filter_indices(&l, &order, f)))
        });
    }
    filter.finish();

    let mut grown = l.clone();
    grown.push_str("report_50_5000.txt", ItemMeta::default());
    let new_item = (grown.len() - 1) as u32;
    c.bench_function("insert position 100k", |b| {
        b.iter(|| black_box(insert_position(&grown, &order, SortOrder::default(), new_item)))
    });

    let sources: Vec<RenameSource> = input
        .iter()
        .take(1000)
        .map(|(n, m)| RenameSource { name: n.clone(), is_dir: m.attrs != 0, modified: m.modified })
        .collect();
    let options = RenameOptions {
        search: r"_(\d+)_".into(),
        replace: "-$1-".into(),
        use_regex: true,
        pattern: "{name} {n}".into(),
        digits: 4,
        ..Default::default()
    };
    let exists = |_: &str| false;
    let date = |_: i64| "2026-01-01".to_owned();
    let ctx = FolderContext {
        rules: NameRules::WINDOWS,
        case: PathCase::Insensitive,
        exists: &exists,
        date: &date,
        today: "2026-11-06".into(),
    };
    c.bench_function("rename preview 1k", |b| b.iter(|| black_box(preview(&sources, &options, &ctx))));
}

criterion_group!(benches, bench);
criterion_main!(benches);
