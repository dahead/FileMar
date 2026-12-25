//! Administrator rights on macOS: AppleScript's `do shell script … with administrator privileges`, which asks in the
//! system's own password window. The script ends as soon as the program is started.

use crate::ElevationFailure;
use crate::common::exec_line::shell_quote;
use crate::unix::elevation::{AdminProgram, AdminPrompt, Answer};
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::process::{Command, Output, Stdio};

const OSASCRIPT: &str = "/usr/bin/osascript";
/// Runs its argument as root.
const SCRIPT: &str = "on run argv\ndo shell script (item 1 of argv) with administrator privileges\nend run";
/// How the error of a question the user closed ends (`userCanceledErr`).
const USER_CANCELED: &str = "(-128)";

pub(super) struct AdminScript;

impl AdminPrompt for AdminScript {
    fn command(&self, program: &AdminProgram, args: &[OsString], dir: &Path) -> io::Result<Command> {
        let mut command = Command::new(OSASCRIPT);
        command.args(["-e", SCRIPT]).arg(shell_line(program.path(), args, dir));
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        Ok(command)
    }

    fn answer(&self, end: &Output) -> Answer {
        if end.status.success() {
            return Answer::Allowed;
        }
        let said = String::from_utf8_lossy(&end.stderr);
        let said = said.trim();
        if said.ends_with(USER_CANCELED) {
            return Answer::Declined;
        }
        Answer::Failed(match said.is_empty() {
            true => ElevationFailure::NotAuthorized,
            false => ElevationFailure::Told(said.to_owned()),
        })
    }
}

/// The line for the shell that starts `program` in `dir` and leaves it running on its own.
fn shell_line(program: &Path, args: &[OsString], dir: &Path) -> OsString {
    let mut line = b"cd -- ".to_vec();
    shell_quote(&mut line, dir.as_os_str().as_bytes());
    line.extend(b" && {");
    for word in std::iter::once(program.as_os_str()).chain(args.iter().map(OsString::as_os_str)) {
        line.push(b' ');
        shell_quote(&mut line, OsStr::as_bytes(word));
    }
    line.extend(b" </dev/null >/dev/null 2>&1 & }");
    OsString::from_vec(line)
}
