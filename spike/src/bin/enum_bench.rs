//! Measures folder enumeration, sorting and filtering on a generated test folder.
//!
//! Usage: enum_bench [--files N] [--dir PATH] [--runs R]
//! The test folder is created on first use (N files, 1 % of them folders) and reused afterwards.

use filemar_spike::enumerate::{self, Method};
use filemar_spike::listing::Listing;
use filemar_spike::order::{self, Filter, SortKey};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const EXTENSIONS: [&str; 8] = ["txt", "pdf", "docx", "xlsx", "png", "rs", "log", "zip"];

struct Args {
    files: usize,
    dir: PathBuf,
    runs: usize,
}

fn parse_args() -> Args {
    let mut files = 100_000;
    let mut dir = None;
    let mut runs = 9;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--files" => files = it.next().and_then(|v| v.parse().ok()).expect("--files N"),
            "--dir" => dir = it.next().map(PathBuf::from),
            "--runs" => runs = it.next().and_then(|v| v.parse().ok()).expect("--runs R"),
            other => panic!("unknown argument {other}"),
        }
    }
    let dir = dir.unwrap_or_else(|| std::env::temp_dir().join(format!("filemar-bench-{files}")));
    Args { files, dir, runs }
}

/// Creates the test folder with `files` entries unless it already has that many.
fn ensure_test_folder(dir: &Path, files: usize) -> std::io::Result<()> {
    if std::fs::read_dir(dir).map(|d| d.count()).unwrap_or(0) == files {
        return Ok(());
    }
    println!("Creating {files} entries in {} ...", dir.display());
    let start = Instant::now();
    std::fs::create_dir_all(dir)?;
    for i in 0..files {
        if i % 100 == 0 {
            std::fs::create_dir_all(dir.join(format!("Folder {i:06}")))?;
            continue;
        }
        let ext = EXTENSIONS[i % EXTENSIONS.len()];
        let path = dir.join(format!("Report_{}_{i:06}.{ext}", i % 37));
        // Some files get content so sizes differ.
        let len = (i * 7919) % 5000;
        std::fs::write(path, vec![b'x'; if i % 10 == 0 { len } else { 0 }])?;
    }
    println!("Created in {:.1} s", start.elapsed().as_secs_f64());
    Ok(())
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn ms(d: Duration) -> String {
    format!("{:8.2} ms", d.as_secs_f64() * 1000.0)
}

/// Lists the folder once; returns (time to first batch, total time incl. merging, listing).
fn list_once(dir: &Path, method: Method) -> (Duration, Duration, Listing) {
    let start = Instant::now();
    let mut first = None;
    let mut all = Listing::with_capacity(0);
    enumerate::enumerate(dir, method, &mut |batch| {
        first.get_or_insert_with(|| start.elapsed());
        all.append(batch);
    })
    .expect("enumeration failed");
    (first.unwrap_or_default(), start.elapsed(), all)
}

fn bench_enumeration(args: &Args) -> Listing {
    println!("\n== Enumeration ({} runs, median, warm cache) ==", args.runs);
    let mut best = None;
    for method in Method::all() {
        let _ = list_once(&args.dir, method); // warm-up
        let (mut firsts, mut totals) = (Vec::new(), Vec::new());
        let mut listing = None;
        for _ in 0..args.runs {
            let (f, t, l) = list_once(&args.dir, method);
            firsts.push(f);
            totals.push(t);
            listing = Some(l);
        }
        let listing = listing.unwrap();
        println!(
            "{:<30} first batch {}   complete {}   entries {:>7}   memory {:5.1} MB",
            method.name(),
            ms(median(firsts)),
            ms(median(totals)),
            listing.len(),
            listing.heap_bytes() as f64 / 1_048_576.0
        );
        best.get_or_insert(listing);
    }
    best.unwrap()
}

fn time<T>(runs: usize, mut f: impl FnMut() -> T) -> (Duration, T) {
    let mut times = Vec::new();
    let mut last = None;
    for _ in 0..runs {
        let start = Instant::now();
        last = Some(f());
        times.push(start.elapsed());
    }
    (median(times), last.unwrap())
}

fn bench_sort_filter(listing: &Listing, runs: usize) {
    println!("\n== Sorting ({} entries) ==", listing.len());
    for (key, label) in [
        (SortKey::Name, "name"),
        (SortKey::Size, "size"),
        (SortKey::Modified, "modified"),
        (SortKey::Type, "type"),
    ] {
        let (d, _) = time(runs, || order::sorted_indices(listing, key, false));
        let (dd, _) = time(runs, || order::sorted_indices(listing, key, true));
        println!("{label:<10} ascending {}   descending {}", ms(d), ms(dd));
    }
    let by_name = order::sorted_indices(listing, SortKey::Name, false);
    println!("\n== Filtering (on the name-sorted order) ==");
    for text in ["r", "report_12", "_0999", "*.pdf", "rep*_3?_*.txt", "no-such-name"] {
        let filter = Filter::new(text).unwrap();
        let (d, hits) = time(runs, || order::filter_indices(listing, &by_name, &filter));
        println!("{text:<16} {}   matches {:>7}", ms(d), hits.len());
    }
}

fn main() {
    let args = parse_args();
    ensure_test_folder(&args.dir, args.files).expect("cannot create test folder");
    println!("Folder: {}", args.dir.display());
    println!("Threads: {}", rayon::current_num_threads());
    let listing = bench_enumeration(&args);
    bench_sort_filter(&listing, args.runs);
}
