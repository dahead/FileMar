//! "Connect to server" (Linux): `gio mount` mounts an `smb://`, `sftp://`, `ftp://` or `dav://` address through
//! GVFS, like Nautilus' "Other Locations". gio asks for the user, domain and password on its standard output; the
//! answers go to its input as the questions come (gio runs with `LC_ALL=C`, so the questions are in English). A
//! second password question means the login failed; a question with numbered answers (an unknown host key) is
//! not answered but reported. Afterwards `gio info` names the folder the share appears in. A server's own address (`smb://server`) is
//! mounted the same way, but appears in no folder: `gio list` names the shares.

use filemar_fs::server::{Secret, ShareName, ShareServer, UserName};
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

/// Mounts `address` and returns its local folder; neither a user nor a password: an anonymous login.
pub(super) fn connect(address: &str, user: Option<&UserName>, password: Option<&Secret>) -> io::Result<PathBuf> {
    mount(address, user, password)?;
    local_path(address)
}

/// The disk shares of `server`, one name per line of `gio list`; the login as for [`connect`].
pub(super) fn share_names(
    server: &ShareServer,
    user: Option<&UserName>,
    password: Option<&Secret>,
) -> io::Result<Vec<ShareName>> {
    let address = server.to_string();
    mount(&address, user, password)?;
    let mut command = Command::new("gio");
    command.env("LC_ALL", "C");
    let list = crate::common::capture(command, &["list".into(), address.into()], None)?;
    Ok(String::from_utf8_lossy(&list).lines().filter_map(ShareName::new).collect())
}

fn mount(address: &str, user: Option<&UserName>, password: Option<&Secret>) -> io::Result<()> {
    let mut command = Command::new("gio");
    command.arg("mount");
    if user.is_none() && password.is_none() {
        command.arg("--anonymous");
    }
    let (user, password) = (user.map_or("", UserName::as_str), password.map_or("", Secret::expose));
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
        let said = errors.lines().last().map(|line| line.trim().trim_start_matches("gio: ").to_owned());
        return Err(crate::PlatformError::MountFailed(said.filter(|s| !s.is_empty())).into());
    }
    Ok(())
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
                return Err(crate::PlatformError::ServerNoAnswer.into());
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
                return Err(crate::PlatformError::WrongLogin.into());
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
        .ok_or_else(|| crate::PlatformError::ShareNotLocal.into())
}
