//! The global allocator and its memory settings (`PLAN.md` phase 17, 100 MB per instance).
//!
//! - Feature `mimalloc` (default): mimalloc, told to give freed memory back to the OS after 10 ms (its default is
//!   1 s, so a closed 100k tab stayed resident until the allocator happened to purge). The GPU driver and the C
//!   libraries keep using the system allocator, so [`own_memory`] – what mimalloc holds – is filemar's own memory.
//!   mimalloc purges only on later allocator activity (a page freed after the delay ran out), so what the last work
//!   before a pause freed stayed resident until the next work: [`activity`] gives it back once filemar is idle.
//! - Feature `dhat-heap` (off; build with `--no-default-features --features dhat-heap`): a heap profile of the
//!   self-test – every allocation with its call stack, written to `dhat-heap.json` in the current folder when the
//!   self-test ends ("t-end" = still allocated then, "t-gmax" = at the peak). `scripts/dhat_top.py` lists the
//!   largest sites.
//! - Neither: the system allocator.

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "dhat-heap")]
#[global_allocator]
static GLOBAL: dhat::Alloc = dhat::Alloc;

#[cfg(feature = "dhat-heap")]
static PROFILER: std::sync::Mutex<Option<dhat::Profiler>> = std::sync::Mutex::new(None);

/// mimalloc's option numbers (`mi_option_e` in mimalloc v3's `mimalloc.h`; the sys crate names only the old ones).
/// The test `purge_delay_option_has_its_default` catches a renumbering.
#[cfg(feature = "mimalloc")]
const OPTION_PURGE_DELAY: libmimalloc_sys::mi_option_t = 15;

/// Delay before freed memory goes back to the OS, in ms.
#[cfg(feature = "mimalloc")]
const PURGE_DELAY_MS: std::ffi::c_long = 10;

/// Sets the allocator up; first thing in `main`.
pub fn configure() {
    #[cfg(feature = "mimalloc")]
    // SAFETY: a plain option setter of mimalloc; any value is valid, it only changes when memory is purged.
    unsafe {
        libmimalloc_sys::mi_option_set(OPTION_PURGE_DELAY, PURGE_DELAY_MS);
    }
    #[cfg(feature = "dhat-heap")]
    if let Ok(mut p) = PROFILER.lock() {
        *p = Some(dhat::Profiler::new_heap());
    }
}

/// How long the UI must stay without a frame before freed memory is given back.
const IDLE_RELEASE: std::time::Duration = std::time::Duration::from_millis(300);

thread_local! {
    /// The last frame (UI thread) and whether a release is waiting for the idle time.
    static LAST_ACTIVITY: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static RELEASE_PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Called by every frame (`Root::render`): [`IDLE_RELEASE`] after the last one, freed memory goes back to the OS
/// ([`release_free_memory`], once per pause; an idle filemar wakes for nothing).
pub fn activity(cx: &gpui::App) {
    let now = std::time::Instant::now();
    LAST_ACTIVITY.set(Some(now));
    if RELEASE_PENDING.replace(true) {
        return;
    }
    cx.spawn(async move |cx| {
        let mut due = now + IDLE_RELEASE;
        loop {
            let left = due.saturating_duration_since(std::time::Instant::now());
            if !left.is_zero() {
                cx.background_executor().timer(left).await;
            }
            match LAST_ACTIVITY.get().map(|last| last + IDLE_RELEASE) {
                Some(next) if next > due => due = next,
                _ => break,
            }
        }
        RELEASE_PENDING.set(false);
        release_free_memory();
    })
    .detach();
}

/// Gives the memory freed so far back to the OS at once: the empty pages the calling thread's heap still keeps,
/// and the freed ranges of every arena without waiting for their purge delay. Once per pause on the UI thread, and
/// before every memory figure of the self-test (it measures what an idle filemar holds).
pub fn release_free_memory() {
    #[cfg(feature = "mimalloc")]
    // SAFETY: mimalloc's collect of the calling thread's heap; no pointers are passed.
    unsafe {
        libmimalloc_sys::mi_collect(true);
    }
}

/// filemar's own memory in bytes: what mimalloc holds for all Rust code (GPUI included), without the GPU driver and
/// the C libraries. Linux: the resident pages of mimalloc's mappings (it names them `mimalloc`); elsewhere, or on
/// kernels without mapping names, mimalloc's own committed memory (exact on Windows, an upper bound on Linux).
/// `None` with another allocator.
pub fn own_memory(platform: &dyn filemar_platform::Platform) -> Option<u64> {
    #[cfg(feature = "mimalloc")]
    {
        platform.named_memory("mimalloc").filter(|&b| b > 0).or_else(committed)
    }
    #[cfg(not(feature = "mimalloc"))]
    {
        let _ = platform;
        None
    }
}

/// mimalloc's own committed memory, from its statistics (kept in every build). Not `mi_process_info`: on Windows
/// that reports the commit charge of the whole process (`PagefileUsage`: GPU driver, system heaps and all).
/// Allocates the JSON text, so only for the self-test.
#[cfg(feature = "mimalloc")]
fn committed() -> Option<u64> {
    // SAFETY: with no buffer mimalloc allocates the NUL-terminated text itself (or returns null); it is read here and
    // freed exactly once with `mi_free`.
    let text = unsafe {
        let json = libmimalloc_sys::mi_stats_get_json(0, std::ptr::null_mut());
        if json.is_null() {
            return None;
        }
        let text = std::ffi::CStr::from_ptr(json).to_string_lossy().into_owned();
        libmimalloc_sys::mi_free(json.cast());
        text
    };
    current_of(&text, "committed")
}

/// The `current` value of the statistic `name` in mimalloc's JSON statistics
/// (`"name": { "total": 1, "peak": 2, "current": 3 }`).
#[cfg(feature = "mimalloc")]
fn current_of(json: &str, name: &str) -> Option<u64> {
    let entry = &json[json.find(&format!("\"{name}\":"))?..];
    let entry = &entry[..entry.find('}')?];
    let value = &entry[entry.find("\"current\":")? + "\"current\":".len()..];
    value.trim().parse().ok()
}

/// Writes the heap profile (feature `dhat-heap`); the self-test calls it before quitting with `exit`, which skips
/// destructors.
pub fn finish_profile() {
    #[cfg(feature = "dhat-heap")]
    if let Ok(mut p) = PROFILER.lock() {
        drop(p.take());
    }
}

#[cfg(all(test, feature = "mimalloc"))]
mod tests {
    #[test]
    fn purge_delay_option_has_its_default() {
        // Tests do not call `configure`: the option still holds mimalloc v3's default of 1000 ms. Another value means
        // `OPTION_PURGE_DELAY` points at another option.
        // SAFETY: a plain option getter.
        let delay = unsafe { libmimalloc_sys::mi_option_get(super::OPTION_PURGE_DELAY) };
        assert_eq!(delay, 1000);
    }

    #[test]
    fn own_committed_memory_comes_from_mimalloc_statistics() {
        let json = r#"{ "page_committed": { "total": 1, "peak": 2, "current": 3 },
  "committed": { "total": 10, "peak": 20, "current": 30 }, "reset": { "total": 0, "peak": 0, "current": 0 } }"#;
        assert_eq!(super::current_of(json, "committed"), Some(30));
        assert_eq!(super::current_of(json, "missing"), None);
        // The real statistics: something is committed once the test runs.
        assert!(super::committed().is_some_and(|b| b > 0));
    }
}
