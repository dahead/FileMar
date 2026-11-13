//! What runs in an embedded shell's console: Windows has no foreground process group, so the processes below the
//! shell are looked at instead. The shell "has the terminal" when everything below it is the shell program itself
//! (Git Bash's `bash.exe` starts the real `bash.exe`; a shell started inside a shell is a shell as well); any other
//! program – python, ssh, a pager – may be reading the input.

use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

struct Entry {
    pid: u32,
    parent: u32,
    /// The program's file name, lowercase.
    exe: String,
}

/// When `process` was created (100 ns units), `None` when it cannot be asked.
fn created(process: HANDLE) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [creation, exit, kernel, user] = &mut times;
    // SAFETY: `process` is an open process handle; the four pointers refer to live FILETIMEs.
    unsafe { GetProcessTimes(process, creation, exit, kernel, user) }.ok()?;
    Some((times[0].dwHighDateTime as u64) << 32 | times[0].dwLowDateTime as u64)
}

fn created_pid(pid: u32) -> Option<u64> {
    // SAFETY: plain call; the handle is owned and closed below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    // SAFETY: `handle` was just opened and is owned by nothing else.
    let handle = unsafe { OwnedHandle::from_raw_handle(handle.0 as RawHandle) };
    created(HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&handle) as _))
}

/// Every running process (pid, parent, program name); `None` when the list cannot be read.
fn processes() -> Option<Vec<Entry>> {
    // SAFETY: plain call; the snapshot handle is owned and closed when it drops.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    // SAFETY: `snapshot` was just created and is owned by nothing else.
    let owned = unsafe { OwnedHandle::from_raw_handle(snapshot.0 as RawHandle) };
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut out = Vec::with_capacity(256);
    // SAFETY: `snapshot` is open while `owned` lives; `entry` has its size set.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
        let exe = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
        out.push(Entry { pid: entry.th32ProcessID, parent: entry.th32ParentProcessID, exe });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    drop(owned);
    Some(out)
}

/// Whether everything running below the shell `process` is the shell program itself. `false` when that cannot be
/// told (then nothing is typed into the terminal).
pub fn only_the_shell_runs(process: HANDLE) -> bool {
    // SAFETY: `process` is an open process handle.
    let shell = unsafe { GetProcessId(process) };
    let (Some(started), Some(all)) = (created(process), processes()) else { return false };
    let Some(shell_exe) = all.iter().find(|e| e.pid == shell).map(|e| e.exe.as_str()) else { return false };
    // Walk the tree below the shell. A parent id can belong to a process that ended long ago and whose id the
    // shell (or one of its children) got: a real child was created after its parent.
    let mut parents = vec![(shell, started)];
    while let Some((parent, parent_created)) = parents.pop() {
        for child in all.iter().filter(|e| e.parent == parent && e.pid != parent && e.pid != shell) {
            match created_pid(child.pid) {
                Some(at) if at < parent_created => {}
                Some(_) if child.exe != shell_exe => return false,
                Some(at) => parents.push((child.pid, at)),
                // It cannot be asked (ended meanwhile, or protected): count it as a program.
                None => return false,
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::only_the_shell_runs;
    use std::os::windows::io::AsRawHandle;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HANDLE;

    /// `cmd.exe` with `args`, reading from a pipe this test holds (so `/k` waits for input).
    fn shell(args: &[&str]) -> Child {
        let mut command = Command::new("cmd.exe");
        command.arg("/d").args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
        command.spawn().unwrap()
    }

    /// Whether the answer for `child` becomes `wanted` within 10 s (programs start with a delay).
    fn settles(child: &Child, wanted: bool) -> bool {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if only_the_shell_runs(HANDLE(child.as_raw_handle())) == wanted {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    #[test]
    fn a_program_below_the_shell_is_noticed() {
        let mut idle = shell(&["/k"]);
        let mut nested = shell(&["/k", "cmd.exe /d /k"]);
        let mut busy = shell(&["/c", "ping -n 20 127.0.0.1"]);
        assert!(settles(&busy, false), "ping runs below the shell");
        // The inner shell has started by now as well.
        assert!(settles(&idle, true), "a shell waiting for input has the terminal");
        assert!(settles(&nested, true), "a shell inside a shell is a shell");
        for child in [&mut idle, &mut nested, &mut busy] {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
