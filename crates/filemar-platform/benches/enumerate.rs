//! Folder enumeration with the native `DirReader` (targets: first rows < 10 ms, all < 50 ms Linux / 60 ms Windows): a complete listing of 100,000 files
//! and the time until the first entry arrives (the UI shows the first rows from it).
//!
//! The test folder is created once under `target/bench-data/enum-100k` (takes a while the first time) and reused.
//! Run: `cargo bench -p filemar-platform` (or `scripts/bench.ps1` / `bench.sh` to compare with the baseline).

use criterion::{Criterion, criterion_group, criterion_main};
use filemar_core::listing::Listing;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const N: usize = 100_000;
const EXTENSIONS: [&str; 8] = ["txt", "pdf", "jpg", "rs", "docx", "zip", "log", "png"];

fn test_folder() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bench-data/enum-100k");
    let marker = dir.join(".complete");
    if marker.exists() {
        return dir;
    }
    eprintln!("creating {N} files in {} (only once)", dir.display());
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..N {
        let path = if i % 50 == 0 {
            dir.join(format!("Folder {i:06}"))
        } else {
            dir.join(format!("report_{}_{i:06}.{}", i % 100, EXTENSIONS[i % EXTENSIONS.len()]))
        };
        if i % 50 == 0 {
            std::fs::create_dir_all(path).unwrap();
        } else {
            std::fs::write(path, b"x").unwrap();
        }
    }
    std::fs::write(&marker, b"").unwrap();
    dir
}

fn enumerate(c: &mut Criterion) {
    let dir = test_folder();
    let reader = filemar_platform::current().dir_reader();
    let mut group = c.benchmark_group("enumerate");
    group.sample_size(20).measurement_time(Duration::from_secs(8));
    group.bench_function("listing 100k", |b| {
        b.iter(|| {
            let mut listing = Listing::with_capacity(N + 1);
            reader.read_dir(&dir, &mut |name, meta| listing.push_os(name, meta)).unwrap();
            assert!(listing.len() > N);
            black_box(listing)
        })
    });
    group.bench_function("first entry 100k", |b| {
        b.iter_custom(|iters| {
            let mut total = Duration::ZERO;
            for _ in 0..iters {
                let start = Instant::now();
                let mut first = None;
                reader
                    .read_dir(&dir, &mut |_, _| {
                        first.get_or_insert_with(|| start.elapsed());
                    })
                    .unwrap();
                total += first.unwrap();
            }
            total
        })
    });
    group.finish();
}

criterion_group!(benches, enumerate);
criterion_main!(benches);
