//! Command lines for starting programs on Windows, where a process gets one string and splits it itself. Two
//! sets of rules exist: programs split with `CommandLineToArgvW`, batch files (`.cmd`, `.bat`) are run by
//! `cmd.exe`, which first expands `%variables%` and treats `& | < > ^ ( )` outside quotes as its own syntax. An
//! argument quoted for the first is not safe for the second: a path like `C:\R&D\x.txt` has no space, stays
//! unquoted, and cmd.exe runs what follows the `&` as a command.

use std::fmt;
use std::io;
use std::path::Path;

/// An argument a batch file cannot be given: it holds a line break, which `cmd.exe` cannot pass on. The error
/// inside the `io::Error` of [`windows_line`].
#[derive(Debug)]
pub struct LineBreakForBatch;

impl fmt::Display for LineBreakForBatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(filemar_i18n::t("common.batch_file_no_line_break"))
    }
}

impl std::error::Error for LineBreakForBatch {}

/// Is `program` a batch file, run by `cmd.exe`?
pub(crate) fn is_batch_file(program: &Path) -> bool {
    program
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["cmd", "bat"].iter().any(|b| e.eq_ignore_ascii_case(b)))
}

/// The arguments as one command line for `program`. Fails for an argument a batch file cannot be given safely.
pub fn windows_line(program: &Path, args: &[String]) -> io::Result<String> {
    let batch = is_batch_file(program);
    let mut line = String::new();
    for arg in args {
        if !line.is_empty() {
            line.push(' ');
        }
        if batch {
            batch_arg(&mut line, arg)?;
        } else {
            program_arg(&mut line, arg);
        }
    }
    Ok(line)
}

/// One argument for a program (`CommandLineToArgvW` rules).
fn program_arg(out: &mut String, arg: &str) {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        out.push_str(arg);
        return;
    }
    out.push('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
}

/// One argument for a batch file, the way Rust's standard library passes them since CVE-2024-24576: always in
/// quotes (inside them `& | < > ^ ( )` are plain text), a quote doubled, and every `%` followed by a variable
/// expression that expands to nothing (`%%cd:~,%` leaves a single `%`), so no `%name%` in the argument is
/// expanded – an expansion could yield a quote and end the quoting. Line breaks cannot be passed at all.
fn batch_arg(out: &mut String, arg: &str) -> io::Result<()> {
    if arg.contains(['\r', '\n', '\0']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, LineBreakForBatch));
    }
    out.push('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            backslashes += 1;
        } else {
            match c {
                // Backslashes before a quote would escape it for the program: doubled, they stay backslashes.
                '"' => {
                    out.extend(std::iter::repeat_n('\\', backslashes));
                    out.push('"');
                }
                '%' => out.push_str("%%cd:~,"),
                _ => {}
            }
            backslashes = 0;
        }
        out.push(c);
    }
    // Backslashes before the closing quote would escape it for the program the batch file starts.
    out.extend(std::iter::repeat_n('\\', backslashes));
    out.push('"');
    Ok(())
}
