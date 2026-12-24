//! A sandbox for `ffmpeg` and `ffprobe`. They parse every video of a folder the user looks at – also downloads – so a
//! prepared file that takes one of them over must find nothing to do: inside (macOS' own `sandbox-exec`) there is no
//! network, nothing can be written, no other program started and no service of the system asked, and of the user's
//! home, the other volumes and the temporary folders only the video itself can be read. Where the sandbox does not
//! work, the programs run without it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const SANDBOX: &str = "/usr/bin/sandbox-exec";

/// The rules, of which the last one that fits counts. Paths come in as parameters, so nothing has to be escaped.
const RULES: &str = r#"(version 1)
(allow default)
(deny network*)
(deny mach-lookup)
(deny process-fork)
(deny signal)
(allow signal (target self))
(deny file-write*)
(allow file-write* (literal "/dev/null"))
(deny file-read-data
    (subpath (param "HOME"))
    (subpath "/Volumes")
    (subpath "/private/tmp")
    (subpath "/private/var/folders"))
(allow file-read-data (literal (param "PROGRAM")) (literal (param "INPUT")))"#;

/// `program` reading the video `input`: in the sandbox where that works. The caller adds the arguments.
pub(super) fn reader(program: &Path, input: &Path) -> Command {
    if available(program) { confined(program, input) } else { Command::new(program) }
}

/// Whether `ffmpeg` and `ffprobe` start in the sandbox on this system, tried once with the first of them asked for.
fn available(program: &Path) -> bool {
    // Set by the first try; process-wide because the system does not change while filemar runs.
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        let mut probe = confined(program, Path::new("/dev/null"));
        probe.arg("-version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let works = probe.status().is_ok_and(|status| status.success());
        if !works {
            crate::common::diagnostic(format_args!("ffmpeg does not start in the sandbox and runs without it"));
        }
        works
    })
}

fn confined(program: &Path, input: &Path) -> Command {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/Users"));
    let mut command = Command::new(SANDBOX);
    command.arg("-p").arg(RULES);
    for (name, path) in [("HOME", home.as_path()), ("PROGRAM", program), ("INPUT", input)] {
        // The rules see the paths links lead to.
        let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let mut parameter = OsString::from(name);
        parameter.push("=");
        parameter.push(real);
        command.arg("-D").arg(parameter);
    }
    command.arg(program);
    command
}
