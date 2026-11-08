//! The global allocator and its memory settings (`PLAN.md` phase 17, 100 MB per instance).
//!
//! - Feature `mimalloc` (default): mimalloc, told to give freed memory back to the OS after 10 ms (its default is
//!   1 s, so a closed 100k tab stayed resident until the allocator happened to purge). The GPU driver and the C
//!   libraries keep using the system allocator, so [`own_memory`] – what mimalloc holds – is filemar's own memory.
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

/// filemar's own memory in bytes: what mimalloc holds for all Rust code (GPUI included), without the GPU driver and
/// the C libraries. Linux: the resident pages of mimalloc's mappings (it names them `mimalloc`); elsewhere, or on
/// kernels without mapping names, mimalloc's committed memory (exact on Windows, an upper bound on Linux). `None`
/// with another allocator.
pub fn own_memory(platform: &dyn filemar_platform::Platform) -> Option<u64> {
    #[cfg(feature = "mimalloc")]
    {
        platform.named_memory("mimalloc").filter(|&b| b > 0).or_else(|| Some(committed()))
    }
    #[cfg(not(feature = "mimalloc"))]
    {
        let _ = platform;
        None
    }
}

#[cfg(feature = "mimalloc")]
fn committed() -> u64 {
    let (mut elapsed, mut user, mut system, mut rss, mut peak_rss) = (0, 0, 0, 0, 0);
    let (mut commit, mut peak_commit, mut faults) = (0, 0, 0);
    // SAFETY: every pointer refers to a live local `usize`, as the function expects.
    unsafe {
        libmimalloc_sys::mi_process_info(
            &mut elapsed,
            &mut user,
            &mut system,
            &mut rss,
            &mut peak_rss,
            &mut commit,
            &mut peak_commit,
            &mut faults,
        );
    }
    commit as u64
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
}
