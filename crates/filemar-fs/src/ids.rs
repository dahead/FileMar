//! Unique ids for windows and tab groups, unique temporary names and numbers unique in the process (tab ids; no
//! external crate needed).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

// Counted here only; process-wide so every id of the process is unique.
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A 32-character lowercase hex id, unique within and across runs (time, process id, counter).
pub fn new_id() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let a = mix(nanos ^ u64::from(std::process::id()).rotate_left(32));
    let b = mix(count.wrapping_add(nanos.rotate_left(17)));
    format!("{a:016x}{b:016x}")
}

/// A number unique within the process, never 0 (tab ids, which must stay unique across all windows of the process
/// because tabs move between them). It shares [`new_id`]'s counter, which takes each count once either way.
pub fn next_number() -> u64 {
    COUNTER.fetch_add(1, Ordering::Relaxed) + 1
}

/// SplitMix64 finalizer: spreads the bits so ids do not look sequential.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
