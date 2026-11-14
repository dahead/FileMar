//! Benchmarks for the nodes of a plugin (API 0.9) on their way from the plugin host to the list: 100,000 nodes
//! built into the compact list (texts in one string), encoded into a message and decoded again, and appended batch
//! by batch.
//!
//! Run: `cargo bench -p filemar-plugin-host` (or `scripts/bench.ps1` / `bench.sh` to compare with the baseline).

use criterion::{Criterion, criterion_group, criterion_main};
use filemar_plugin_host::protocol::{NodeList, NodeParts, Value};
use std::hint::black_box;

const N: usize = 100_000;

/// Ids and labels like a remote folder's files.
fn texts() -> Vec<(String, String)> {
    (0..N).map(|i| (format!("/srv/data/file_{i:06}.dat"), format!("file_{i:06}.dat"))).collect()
}

/// Nodes of one type with a size, a time and a text each.
fn build(texts: &[(String, String)]) -> NodeList {
    let mut list = NodeList::default();
    list.reserve_exact(N, N * 40);
    for (i, (id, label)) in texts.iter().enumerate() {
        let parts = NodeParts { id, label, node_type: "file", ..NodeParts::default() };
        list.push(parts, [Value::Number(i as i64), Value::Number(1_700_000_000), Value::Text("data")]);
    }
    list
}

fn nodes(c: &mut Criterion) {
    let texts = texts();
    c.bench_function("nodes/build_100k", |b| b.iter(|| black_box(build(&texts))));
    let list = build(&texts);
    c.bench_function("nodes/encode_100k", |b| b.iter(|| black_box(postcard::to_allocvec(&list).unwrap())));
    let bytes = postcard::to_allocvec(&list).unwrap();
    c.bench_function("nodes/decode_100k", |b| b.iter(|| black_box(postcard::from_bytes::<NodeList>(&bytes).unwrap())));
    let batches: Vec<NodeList> = texts.chunks(N / 20).map(build).collect();
    c.bench_function("nodes/append_20_batches_100k", |b| {
        b.iter(|| {
            let mut all = NodeList::default();
            for batch in batches.iter().cloned() {
                all.append(batch);
            }
            black_box(all)
        })
    });
}

criterion_group!(benches, nodes);
criterion_main!(benches);
