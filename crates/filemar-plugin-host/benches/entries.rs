//! Benchmarks for the entries of a virtual file system (API 0.9) on their way from the plugin host to the list:
//! 100,000 entries built into the compact list (texts in one string), encoded into a message and decoded again, and
//! appended batch by batch.
//!
//! Run: `cargo bench -p filemar-plugin-host` (or `scripts/bench.ps1` / `bench.sh` to compare with the baseline).

use criterion::{Criterion, criterion_group, criterion_main};
use filemar_plugin_host::protocol::{EntryList, EntryParts};
use std::hint::black_box;

const N: usize = 100_000;

/// Ids and labels like a remote folder's files, with a size, a time and one cell each.
fn texts() -> Vec<(String, String)> {
    (0..N).map(|i| (format!("/srv/data/file_{i:06}.dat"), format!("file_{i:06}.dat"))).collect()
}

fn build(texts: &[(String, String)]) -> EntryList {
    let mut list = EntryList::default();
    list.reserve_exact(N, N * 40);
    for (i, (id, label)) in texts.iter().enumerate() {
        let parts =
            EntryParts { id, label, bytes: i as u64, modified: 1_700_000_000, flags: 6, ..EntryParts::default() };
        list.push(parts, ["data"]);
    }
    list
}

fn entries(c: &mut Criterion) {
    let texts = texts();
    c.bench_function("entries/build_100k", |b| b.iter(|| black_box(build(&texts))));
    let list = build(&texts);
    c.bench_function("entries/encode_100k", |b| b.iter(|| black_box(postcard::to_allocvec(&list).unwrap())));
    let bytes = postcard::to_allocvec(&list).unwrap();
    c.bench_function("entries/decode_100k", |b| {
        b.iter(|| black_box(postcard::from_bytes::<EntryList>(&bytes).unwrap()))
    });
    let batches: Vec<EntryList> = texts.chunks(N / 20).map(build).collect();
    c.bench_function("entries/append_20_batches_100k", |b| {
        b.iter(|| {
            let mut all = EntryList::default();
            for batch in batches.iter().cloned() {
                all.append(batch);
            }
            black_box(all)
        })
    });
}

criterion_group!(benches, entries);
criterion_main!(benches);
