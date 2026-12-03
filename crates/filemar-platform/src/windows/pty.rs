//! Shells in a pseudo console (ConPTY, Windows 10 1809+): the console translates the shell's console API calls
//! into VT sequences on a pipe. Detected shells: PowerShell 7, Windows PowerShell, Command Prompt, Git Bash, WSL.
//!
//! A pseudo console keeps its output pipe open after the shell exited until it is closed, so a waiter thread
//! closes it when the process ends; the reader then reaches the end of the output.

use super::util::wide;
use crate::pty::{PtyControl, PtySize, SpawnedPty};
use crate::windows::util::WinIo;
use filemar_core::launch::{ShellFamily, ShellId, ShellInfo};
use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::System::Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, INFINITE,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

fn env_path(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(|| PathBuf::from(default), PathBuf::from)
}

/// `name` in one of the `PATH` folders.
fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(name)).find(|p| p.is_file())
}

pub(super) fn shells() -> Vec<ShellInfo> {
    let system = env_path("SystemRoot", r"C:\Windows").join("System32");
    let programs = env_path("ProgramFiles", r"C:\Program Files");
    let shell = |id: &str, name: &str, program: PathBuf, args: &[&str], family| ShellInfo {
        id: ShellId::Detected(id.into()),
        name: name.into(),
        program,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        family,
    };
    let pwsh = Some(programs.join(r"PowerShell\7\pwsh.exe")).filter(|p| p.is_file()).or_else(|| on_path("pwsh.exe"));
    let candidates = [
        pwsh.map(|p| shell("pwsh", "PowerShell 7", p, &["-NoLogo"], ShellFamily::PowerShell)),
        Some(shell(
            "powershell",
            "Windows PowerShell",
            system.join(r"WindowsPowerShell\v1.0\powershell.exe"),
            &["-NoLogo"],
            ShellFamily::PowerShell,
        )),
        Some(shell("cmd", "Command Prompt", system.join("cmd.exe"), &[], ShellFamily::Cmd)),
        Some(shell("git-bash", "Git Bash", programs.join(r"Git\bin\bash.exe"), &["--login", "-i"], ShellFamily::Posix)),
        Some(shell("wsl", "WSL", system.join("wsl.exe"), &[], ShellFamily::Other)),
    ];
    candidates.into_iter().flatten().filter(|s| s.program.is_file()).collect()
}

/// Command line: the program quoted, then the arguments, each quoted when it needs it (the user's own shells).
fn command_line(shell: &ShellInfo) -> Vec<u16> {
    let mut line = format!("\"{}\"", shell.program.display());
    for arg in &shell.args {
        line.push(' ');
        push_arg(&mut line, arg);
    }
    wide(line)
}

/// `arg` as the C runtime reads it back: as it is without spaces or quotes, else in quotes, with the backslashes
/// before a quote (and before the closing quote) doubled and the quote escaped.
fn push_arg(line: &mut String, arg: &str) {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        line.push_str(arg);
        return;
    }
    let backslashes = |line: &mut String, n: usize| line.extend(std::iter::repeat_n('\\', n));
    line.push('"');
    let mut run = 0;
    for c in arg.chars() {
        match c {
            '\\' => {
                run += 1;
                continue;
            }
            '"' => {
                backslashes(line, run * 2 + 1);
                line.push('"');
            }
            _ => {
                backslashes(line, run);
                line.push(c);
            }
        }
        run = 0;
    }
    backslashes(line, run * 2);
    line.push('"');
}

fn coord(size: PtySize) -> COORD {
    COORD { X: size.cols.min(i16::MAX as u16) as i16, Y: size.rows.min(i16::MAX as u16) as i16 }
}

/// A pipe as two owned handles (read end, write end).
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    // SAFETY: both out-pointers are valid; on success the handles are owned by the returned values.
    unsafe {
        CreatePipe(&mut read, &mut write, None, 0).io()?;
        Ok((OwnedHandle::from_raw_handle(read.0 as RawHandle), OwnedHandle::from_raw_handle(write.0 as RawHandle)))
    }
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle() as _)
}

/// The pseudo console, closed once (by the waiter when the shell exits, or when filemar ends it).
struct Console(Mutex<Option<HPCON>>);

impl Console {
    fn close(&self) {
        if let Some(hpc) = self.0.lock().ok().and_then(|mut c| c.take()) {
            // SAFETY: `hpc` came from CreatePseudoConsole and is closed exactly once (taken out of the option).
            unsafe { ClosePseudoConsole(hpc) };
        }
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        self.close();
    }
}

pub(super) fn spawn(shell: &ShellInfo, dir: &Path, size: PtySize) -> io::Result<SpawnedPty> {
    let (input_read, input_write) = pipe()?;
    let (output_read, output_write) = pipe()?;
    // SAFETY: the pipe handles are valid; the console duplicates them, ours are closed when they drop below.
    let hpc = unsafe { CreatePseudoConsole(coord(size), raw(&input_read), raw(&output_write), 0).io()? };
    drop((input_read, output_write));
    let console = Arc::new(Console(Mutex::new(Some(hpc))));
    let process = match start_process(shell, dir, hpc) {
        Ok(process) => Arc::new(process),
        Err(e) => {
            console.close();
            return Err(e);
        }
    };
    // Made before the waiter: when that thread cannot start, dropping it ends the shell and closes the console.
    let control = ConPty { console, process };
    let (waited, closer) = (control.process.clone(), control.console.clone());
    std::thread::Builder::new().name("conpty-wait".into()).spawn(move || {
        // SAFETY: the process handle stays open while `waited` lives.
        unsafe { WaitForSingleObject(raw(&waited), INFINITE) };
        closer.close();
    })?;
    Ok(SpawnedPty {
        reader: Box::new(File::from(output_read)),
        writer: Box::new(File::from(input_write)),
        control: Box::new(control),
    })
}

/// Starts the shell attached to the pseudo console `hpc`; returns its process handle.
fn start_process(shell: &ShellInfo, dir: &Path, hpc: HPCON) -> io::Result<OwnedHandle> {
    let mut size = 0usize;
    // SAFETY: the first call only reports the size of the attribute list (it fails by design).
    let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut size) };
    let mut buffer = vec![0u8; size];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(buffer.as_mut_ptr().cast());
    // SAFETY: `buffer` has the size the system asked for and outlives every use of `list`.
    unsafe { InitializeProcThreadAttributeList(Some(list), 1, None, &mut size).io()? };
    let result = (|| {
        // SAFETY: the attribute value is the HPCON itself (by value, as documented for this attribute).
        unsafe {
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                Some(hpc.0 as *const std::ffi::c_void),
                size_of::<HPCON>(),
                None,
                None,
            )
            .io()?
        };
        let mut info = STARTUPINFOEXW::default();
        info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // No inherited standard handles: the shell must talk to the pseudo console, not to filemar's console.
        info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        info.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
        info.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
        info.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
        info.lpAttributeList = list;
        let mut cmd = command_line(shell);
        let dir = dir.is_dir().then(|| wide(dir.as_os_str()));
        let mut pi = PROCESS_INFORMATION::default();
        // SAFETY: all pointers refer to live buffers; `cmd` is mutable as CreateProcessW requires.
        unsafe {
            CreateProcessW(
                PCWSTR::null(),
                Some(PWSTR(cmd.as_mut_ptr())),
                None,
                None,
                false,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                None,
                dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
                &info.StartupInfo,
                &mut pi,
            )
            .io()?;
            drop(OwnedHandle::from_raw_handle(pi.hThread.0 as RawHandle));
            Ok(OwnedHandle::from_raw_handle(pi.hProcess.0 as RawHandle))
        }
    })();
    // SAFETY: the list was initialized above and is not used after this.
    unsafe { DeleteProcThreadAttributeList(list) };
    result
}

struct ConPty {
    console: Arc<Console>,
    process: Arc<OwnedHandle>,
}

impl PtyControl for ConPty {
    fn resize(&self, size: PtySize) -> io::Result<()> {
        let console =
            self.console.0.lock().map_err(|_| io::Error::other(filemar_i18n::t("terminal.console_unusable")))?;
        if let Some(hpc) = *console {
            // SAFETY: `hpc` is open while it is in the option (closing takes it out under the same lock).
            unsafe { ResizePseudoConsole(hpc, coord(size)).io()? };
        }
        Ok(())
    }

    fn shell_in_foreground(&self) -> bool {
        super::pty_tree::only_the_shell_runs(raw(&self.process))
    }

    fn kill(&self) {
        // SAFETY: the process handle is open; terminating an exited process just fails.
        let _ = unsafe { TerminateProcess(raw(&self.process), 1) };
        self.console.close();
    }
}

impl Drop for ConPty {
    fn drop(&mut self) {
        self.kill();
    }
}

/// The DNS host name and the NetBIOS name (`%COMPUTERNAME%`), as shells write them in their `file://host/path`
/// folder reports.
pub(super) fn host_names() -> Vec<String> {
    use windows::Win32::System::SystemInformation::{
        COMPUTER_NAME_FORMAT, ComputerNameDnsHostname, ComputerNameNetBIOS, GetComputerNameExW,
    };
    let name = |format: COMPUTER_NAME_FORMAT| {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` holds `len` UTF-16 units; on success `len` is the length written, without the terminator.
        unsafe { GetComputerNameExW(format, Some(windows::core::PWSTR(buf.as_mut_ptr())), &mut len) }.ok()?;
        Some(String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]))
    };
    let mut names: Vec<String> =
        [ComputerNameDnsHostname, ComputerNameNetBIOS].into_iter().filter_map(name).filter(|n| !n.is_empty()).collect();
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}
