//! "Connect to server" (Linux): `gio mount` mounts an `smb://`, `sftp://`, `ftp://` or `dav://` address through
//! GVFS, like Nautilus' "Other Locations". gio asks for the user, domain and password on its standard output; the
//! answers go to its input as the questions come (gio runs with `LC_ALL=C`, so the questions are in English). A
//! second password question means the login failed; a question with numbered answers (an unknown host key) is
//! not answered but reported. Afterwards `gio info` names the folder the share appears in.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// The longest a mount may take (a server that does not answer).
const TIMEOUT: Duration = Duration::from_secs(60);

/// What gio asks for, from the end of its output so far.
#[derive(Debug, PartialEq, Eq)]
enum Question {
    User,
    Domain,
    Password,
    /// A question with numbered answers (an unknown host key): not answered for the user.
    Choice,
}

fn question(output: &str) -> Option<Question> {
    let line = output.rsplit('\n').next()?.trim_end();
    if !line.ends_with(':') {
        return None;
    }
    if line.starts_with("Choice") {
        Some(Question::Choice)
    } else if line.starts_with("Password") {
        Some(Question::Password)
    } else if line.starts_with("User") {
        Some(Question::User)
    } else if line.starts_with("Domain") {
        Some(Question::Domain)
    } else {
        None
    }
}

/// Mounts `address` (user and password may be empty: an anonymous login) and returns its local folder.
pub fn connect(address: &str, user: &str, password: &str) -> io::Result<PathBuf> {
    let mut command = Command::new("gio");
    command.arg("mount");
    if user.is_empty() && password.is_empty() {
        command.arg("--anonymous");
    }
    let mut child = command
        .arg(address)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Err(e) = answer_questions(&mut child, user, password) {
        stop(&mut child);
        return Err(e);
    }
    let mut stderr = child.stderr.take();
    let status = child.wait()?;
    let mut errors = String::new();
    if let Some(err) = stderr.as_mut() {
        let _ = err.read_to_string(&mut errors);
    }
    // Mounting a mounted address fails with "already mounted": the share is there all the same.
    if !status.success() && !errors.contains("already mounted") {
        let message = errors.lines().last().unwrap_or(filemar_core::i18n::t("platform.mount_failed")).trim();
        return Err(io::Error::other(message.trim_start_matches("gio: ").to_owned()));
    }
    local_path(address)
}

/// Answers gio's questions until its output ends (it has mounted or given up); an error when the login cannot
/// go on (no answer, a wrong password, a question for the user). Closes gio's input at the end.
fn answer_questions(child: &mut Child, user: &str, password: &str) -> io::Result<()> {
    let (mut stdin, mut stdout) = (child.stdin.take(), child.stdout.take());
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let Some(out) = stdout.as_mut() else { return };
        let mut buf = [0u8; 256];
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let (mut output, mut asked_password) = (String::new(), false);
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => output.push_str(&String::from_utf8_lossy(&chunk)),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    filemar_core::i18n::t("platform.server_does_not_answer"),
                ));
            }
        }
        let answer = match question(&output) {
            Some(Question::Choice) => {
                // The question (e.g. "Can't verify the identity of …") without its numbered answers.
                let text: Vec<&str> = output
                    .lines()
                    .filter(|l| !l.trim_start().starts_with(['[', 'C']) && !l.trim().is_empty())
                    .collect();
                return Err(io::Error::other(text.join(" ")));
            }
            Some(Question::Password) if asked_password => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    filemar_core::i18n::t("platform.wrong_user_name_password"),
                ));
            }
            Some(Question::Password) => {
                asked_password = true;
                password
            }
            Some(Question::User) => user,
            // Empty: gio takes the default domain (WORKGROUP).
            Some(Question::Domain) => "",
            None => continue,
        };
        output.push('\n');
        if let Some(input) = stdin.as_mut() {
            writeln!(input, "{answer}")?;
            input.flush()?;
        }
    }
    Ok(())
}

/// Ends gio and collects its exit (a killed child that is not waited for stays a zombie until filemar ends).
fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// The folder GVFS shows `address` in (`/run/user/<uid>/gvfs/smb-share:server=…`).
fn local_path(address: &str) -> io::Result<PathBuf> {
    let out = Command::new("gio").args(["info", address]).env("LC_ALL", "C").stderr(Stdio::null()).output()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("local path: "))
        .map(|p| PathBuf::from(p.trim()))
        .ok_or_else(|| io::Error::other(filemar_core::i18n::t("platform.share_has_no_local")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn password_questions_are_recognized() {
        assert_eq!(question("Authentication Required\nPassword: "), Some(Question::Password));
    }

    #[test]
    fn user_questions_with_a_default_are_recognized() {
        assert_eq!(question("Enter password for share\nUser [dh]: "), Some(Question::User));
    }

    #[test]
    fn numbered_questions_are_recognized() {
        assert_eq!(
            question("Can't verify the identity\n[1] Log In Anyway\n[2] Cancel Login\nChoice: "),
            Some(Question::Choice)
        );
    }

    /// gio was killed without a wait in three places: every failed login left a zombie process.
    #[test]
    fn a_stopped_gio_leaves_no_zombie() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        stop(&mut child);
        assert!(!Path::new(&format!("/proc/{pid}")).exists(), "process {pid} is still there");
    }

    #[test]
    fn other_output_is_no_question() {
        assert_eq!(question("Mounting smb://srv/share"), None);
    }
}
