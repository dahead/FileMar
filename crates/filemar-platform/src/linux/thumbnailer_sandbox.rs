//! A sandbox for the desktop's thumbnailers. They parse every file of a folder the user looks at – also
//! downloads – with large decoder libraries, so a prepared file that takes over a thumbnailer must find nothing
//! to do: inside the sandbox (bubblewrap, as Nautilus uses it) the file system is read-only, the user's home,
//! `/tmp` and `/run` (the desktop's sockets) are empty except for the file to show and the output folder, and
//! there is no network. Without `bwrap`, or where it cannot create its namespaces, thumbnailers run as before.
//! The video decoder's programs read their file the same way and write to their standard output only.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const BWRAP: &str = "bwrap";

/// Whether the sandbox works on this system (tried once: a container or a kernel setting may forbid it).
pub(super) fn available() -> bool {
    // Set by the first try; process-wide because the system does not change while filemar runs.
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        let root = Path::new("/");
        let mut probe = command(OsStr::new("true"), root, root);
        probe.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        probe.status().is_ok_and(|status| status.success())
    })
}

/// `program` inside the sandbox; it reads `input` and writes only into `out_dir`. The caller adds the arguments.
pub(super) fn command(program: &OsStr, input: &Path, out_dir: &Path) -> Command {
    let mut command = closed(input);
    command.arg("--bind").arg(out_dir).arg(out_dir);
    command.arg("--").arg(program);
    command
}

/// `program` inside the sandbox; it reads `input` and writes nowhere but to its standard output. The caller adds
/// the arguments.
pub(super) fn reader(program: &OsStr, input: &Path) -> Command {
    let mut command = closed(input);
    command.arg("--").arg(program);
    command
}

/// The sandbox with `input` readable in it, before the program is named.
fn closed(input: &Path) -> Command {
    let mut command = Command::new(BWRAP);
    command
        // No network, no access to other processes, their shared memory or the session's terminal.
        .args(["--unshare-all", "--die-with-parent", "--new-session"])
        .args(["--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp", "--tmpfs", "/run"]);
    if let Some(home) = std::env::home_dir().filter(|home| home.is_absolute() && home != Path::new("/")) {
        command.arg("--tmpfs").arg(home);
    }
    // After the empty folders, so a file below one of them shows up again.
    command.arg("--ro-bind").arg(input).arg(input);
    command
}
