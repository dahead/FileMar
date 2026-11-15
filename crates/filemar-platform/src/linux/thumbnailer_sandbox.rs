//! A sandbox for the desktop's thumbnailers. They parse every file of a folder the user looks at – also
//! downloads – with large decoder libraries, so a prepared file that takes over a thumbnailer must find nothing
//! to do: inside the sandbox (bubblewrap, as Nautilus uses it) the file system is read-only, the user's home,
//! `/tmp` and `/run` (the desktop's sockets) are empty except for the file to show and the output folder, and
//! there is no network. Without `bwrap`, or where it cannot create its namespaces, thumbnailers run as before.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const BWRAP: &str = "bwrap";

/// Whether the sandbox works on this system (tried once: a container or a kernel setting may forbid it).
pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        let root = Path::new("/");
        let mut probe = command(OsStr::new("true"), root, root);
        probe.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        probe.status().is_ok_and(|status| status.success())
    })
}

/// `program` inside the sandbox; it reads `input` and writes only into `out_dir`. The caller adds the arguments.
pub fn command(program: &OsStr, input: &Path, out_dir: &Path) -> Command {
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
    command.arg("--bind").arg(out_dir).arg(out_dir);
    command.arg("--").arg(program);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(program: &str, args: &[&OsStr], input: &Path, out_dir: &Path) -> bool {
        command(OsStr::new(program), input, out_dir).args(args).status().is_ok_and(|s| s.success())
    }

    #[test]
    fn a_thumbnailer_reads_its_file_and_writes_only_its_output() {
        if !available() {
            eprintln!("skipped: no working bwrap on this system");
            return;
        }
        // In the home folder when there is one: it is hidden in the sandbox except for the input file.
        let base = std::env::home_dir().filter(|h| h.is_dir()).unwrap_or_else(std::env::temp_dir);
        let dir = tempfile::tempdir_in(base).unwrap();
        let (input, secret) = (dir.path().join("in.txt"), dir.path().join("secret.txt"));
        std::fs::write(&input, b"picture").unwrap();
        std::fs::write(&secret, b"private").unwrap();
        let out_dir = tempfile::tempdir().unwrap();
        let out = out_dir.path().join("out.png");

        assert!(run("cp", &[input.as_os_str(), out.as_os_str()], &input, out_dir.path()));
        assert_eq!(std::fs::read(&out).unwrap(), b"picture");
        // The file next to the input is not there, and what is written next to it stays in the sandbox's empty
        // home folder: nothing reaches the disk.
        assert!(!run("cat", &[secret.as_os_str()], &input, out_dir.path()));
        let planted = dir.path().join("planted.txt");
        run("cp", &[input.as_os_str(), planted.as_os_str()], &input, out_dir.path());
        assert!(!planted.exists());
        // The input itself is read-only.
        assert!(!run(
            "sh",
            &[OsStr::new("-c"), OsStr::new("echo x >> \"$0\""), input.as_os_str()],
            &input,
            out_dir.path()
        ));
        assert_eq!(std::fs::read(&input).unwrap(), b"picture");
    }
}
