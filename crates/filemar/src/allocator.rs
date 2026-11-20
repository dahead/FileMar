//! The global allocator and its memory settings (`PLAN.md` phase 17, 100 MB per instance).
//!
//! - Feature `mimalloc` (default): mimalloc, told to give freed memory back to the OS after 10 ms (its default is
//!   1 s, so a closed 100k tab stayed resident until the allocator happened to purge). The GPU driver and the C
//!   libraries keep using the system allocator, so what mimalloc holds is filemar's own memory.
//!   mimalloc purges only on later allocator activity (a page freed after the delay ran out), so what the last work
//!   before a pause freed stayed resident until the next work: [`activity`] gives it back once filemar is idle.
//! - Without it: the system allocator.

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// mimalloc's option numbers (`mi_option_e` in mimalloc v3's `mimalloc.h`; the sys crate names only the old ones).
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
