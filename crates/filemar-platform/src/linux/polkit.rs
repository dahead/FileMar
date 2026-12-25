//! Administrator rights on Linux: polkit's `pkexec`, which asks in the desktop's own password window and names the
//! program there.

use crate::ElevationFailure;
use crate::unix::elevation::{AdminProgram, AdminPrompt, Answer};
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::LazyLock;

const PKEXEC: &str = "pkexec";
/// The exit codes `pkexec` has for itself (its manual): the user closed the question, and no permission.
const DISMISSED: i32 = 126;
const NOT_AUTHORIZED: i32 = 127;

pub(super) struct Polkit;

/// `pkexec` is installed; looked up once.
static INSTALLED: LazyLock<bool> = LazyLock::new(|| crate::common::programs::find(PKEXEC, "", &[]).is_some());

impl Polkit {
    pub(super) fn installed() -> bool {
        *INSTALLED
    }
}

impl AdminPrompt for Polkit {
    fn command(&self, program: &AdminProgram, args: &[OsString], dir: &Path) -> io::Result<Command> {
        let mut command = Command::new(PKEXEC);
        // Without a password window of the desktop's it would ask in the terminal filemar was started from. And it
        // starts programs in root's home folder unless told otherwise.
        command.args(["--disable-internal-agent", "--keep-cwd"]).arg(program.path()).args(args).current_dir(dir);
        // The program inherits these: a pipe would end it once filemar is closed.
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        Ok(command)
    }

    /// Any other exit code is the program's own.
    fn answer(&self, end: &Output) -> Answer {
        match end.status.code() {
            Some(DISMISSED) => Answer::Declined,
            Some(NOT_AUTHORIZED) => Answer::Failed(ElevationFailure::NotAuthorized),
            Some(_) | None => Answer::Allowed,
        }
    }
}
