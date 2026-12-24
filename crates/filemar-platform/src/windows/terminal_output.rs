//! Text for the terminal filemar was started from. A release build is a GUI program, which Windows connects to no
//! console: only a redirected output (`filemar --version > file`, a pipe) reaches it by itself.

use std::io::{self, Write as _};
use windows::Win32::Storage::FileSystem::{FILE_TYPE_UNKNOWN, GetFileType};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};

/// The output of the console the process is attached to, whatever its standard output is.
const CONSOLE_OUTPUT: &str = "CONOUT$";

/// Writes `line` to the standard output, or to the console of the program that started filemar. Fails when there is
/// neither (started from Explorer).
pub(super) fn print_line(line: &str) -> io::Result<()> {
    if has_standard_output() {
        return writeln!(io::stdout(), "{line}");
    }
    // SAFETY: takes no pointers; fails when the parent has no console.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }?;
    let mut console = std::fs::OpenOptions::new().write(true).open(CONSOLE_OUTPUT)?;
    // The shell does not wait for a GUI program: its next prompt is there already, so the text starts below it.
    write!(console, "\r\n{line}\r\n")
}

/// Whether the standard output leads anywhere (a file, a pipe, a console of the process' own).
fn has_standard_output() -> bool {
    // SAFETY: both only look at the handle, which is not closed; an invalid one has an unknown type.
    unsafe { GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| !h.is_invalid() && GetFileType(h) != FILE_TYPE_UNKNOWN) }
}
