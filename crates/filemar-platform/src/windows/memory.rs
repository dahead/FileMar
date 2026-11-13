//! Memory use of the process, for the self-test's budget (filemar's own memory at most 100 MB).

use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Threading::GetCurrentProcess;

/// Working set and its peak in bytes.
pub fn memory_usage() -> Option<(u64, u64)> {
    let mut counters =
        PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: `counters` is a valid, correctly sized PROCESS_MEMORY_COUNTERS.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) }.ok()?;
    Some((counters.WorkingSetSize as u64, counters.PeakWorkingSetSize as u64))
}

/// Private working set in bytes (Task Manager's "Memory (private working set)"); older systems without
/// `PROCESS_MEMORY_COUNTERS_EX2` report the private commit (`PrivateUsage`) instead.
pub fn private_memory() -> Option<u64> {
    let mut counters =
        PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
    // SAFETY: `counters` is a valid PROCESS_MEMORY_COUNTERS_EX2 whose size is passed along; the function reads `cb`
    // and fills at most that many bytes.
    unsafe {
        GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(), counters.cb)
    }
    .ok()?;
    let private =
        if counters.PrivateWorkingSetSize != 0 { counters.PrivateWorkingSetSize } else { counters.PrivateUsage };
    Some(private as u64)
}
