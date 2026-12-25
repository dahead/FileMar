//! The disk shares of an SMB server, listed by the system's `smbutil view`. `smbutil` takes a password in its
//! arguments, where every program could read it, or asks for it on its terminal: so it runs in a pseudo terminal of its
//! own and gets the password there. With a server given by its IP address, `smbutil` asks for the shares on SMB's own
//! port whatever port the address names.

use crate::PlatformError;
use crate::types::Credentials;
use crate::unix::bounded_child::kill_group;
use crate::unix::pty::{PtyPair, lead_terminal};
use filemar_fs::server::{Secret, ShareName, ShareServer, UserName};
use objc2::rc::autoreleasepool;
use objc2_foundation::NSString;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const SMBUTIL: &str = "/usr/bin/smbutil";
/// The longest a list may take (a server that does not answer).
const TIMEOUT: Duration = Duration::from_secs(60);

/// Fail instead of asking for a password.
const NEVER_ASK: &str = "-N";
/// Log in as a guest where the server takes no other login.
const ALLOW_GUEST: &str = "-G";
/// Log in anew instead of using a connection the system has to the server, perhaps of another user.
const OWN_SESSION: &str = "-f";

/// The exit codes that say why there is no list (`EX_NOHOST`, `EX_NOPERM`).
const NO_HOST: i32 = 68;
const NO_PERMISSION: i32 = 77;

/// What a user name in a URL holds as it is.
const PLAIN_IN_USER: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// The names of `server`'s disk shares as `credentials` may see them.
pub(super) fn share_names(server: &ShareServer, credentials: &Credentials) -> io::Result<Vec<ShareName>> {
    let user = credentials.user().or(server.user());
    let password = credentials.password();
    let mut command = Command::new(SMBUTIL);
    command.arg("view");
    if user.is_some() || password.is_some() {
        command.arg(OWN_SESSION);
    } else {
        command.arg(ALLOW_GUEST);
    }
    if password.is_none() {
        command.arg(NEVER_ASK);
    }
    command.arg(address(server, user));
    let said = run(command, password)?;
    match said.exit_code {
        Some(0) => Ok(disk_shares(&said.output)),
        Some(NO_PERMISSION) => Err(PlatformError::WrongLogin.into()),
        Some(NO_HOST) => Err(PlatformError::ServerNoAnswer.into()),
        _ => {
            let errors = String::from_utf8_lossy(&said.errors);
            let reason = errors.lines().last().map(|line| line.trim().trim_start_matches("smbutil: ").to_owned());
            Err(PlatformError::MountFailed(reason.filter(|reason| !reason.is_empty())).into())
        }
    }
}

/// The server as `smbutil` takes it: `//domain;user@server:port`.
fn address(server: &ShareServer, user: Option<&UserName>) -> String {
    let encoded = |text| utf8_percent_encode(text, PLAIN_IN_USER).to_string();
    let login = user.map_or(String::new(), |user| match user.as_str().split_once('\\') {
        Some((domain, name)) => format!("{};{}@", encoded(domain), encoded(name)),
        None => format!("{}@", encoded(user.as_str())),
    });
    let port = server.port().map_or(String::new(), |port| format!(":{port}"));
    format!("//{login}{}{port}", server.host())
}

/// What `smbutil` left when it ended.
struct Said {
    /// `None`: a signal ended it.
    exit_code: Option<i32>,
    output: Vec<u8>,
    errors: Vec<u8>,
}

/// Runs `command` in a terminal of its own, where it gets `password` once it asks.
fn run(mut command: Command, password: Option<&Secret>) -> io::Result<Said> {
    let PtyPair { master, slave } = super::pty::open()?;
    // Raw: no character of a password means anything to the terminal.
    let mut modes = tcgetattr(&slave)?;
    modes.make_raw();
    tcsetattr(&slave, OptionalActions::Now, &modes)?;
    lead_terminal(&mut command, slave);
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    // `command` holds this process' copy of the slave side: without it, reading the master ends with the child.
    drop(command);
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let password = password.cloned();
    std::thread::spawn(move || answer(master, password));
    let (sender, ended) = mpsc::channel();
    std::thread::spawn(move || {
        // The few lines of errors fit into their pipe, so they can wait until the output has ended.
        let _ = sender.send(read_all(stdout).and_then(|output| Ok((output, read_all(stderr)?))));
    });
    let failure = match ended.recv_timeout(TIMEOUT) {
        Ok(Ok((output, errors))) => return Ok(Said { exit_code: child.wait()?.code(), output, errors }),
        Ok(Err(e)) => e,
        Err(_) => PlatformError::ServerNoAnswer.into(),
    };
    // While the system's SMB client waits for a server, not even a kill ends the program at once: nobody waits for it.
    std::thread::spawn(move || kill_group(&mut child));
    Err(failure)
}

fn read_all(pipe: Option<impl Read>) -> io::Result<Vec<u8>> {
    let mut all = Vec::new();
    if let Some(mut pipe) = pipe {
        pipe.read_to_end(&mut all)?;
    }
    Ok(all)
}

/// Writes `password` to the terminal `master` when the program in it asks (`Password for server: `), and reads on
/// until the program has ended.
fn answer(master: OwnedFd, mut password: Option<Secret>) {
    let mut terminal = File::from(master);
    let mut asked = Vec::new();
    let mut chunk = [0u8; 256];
    // The end is a read of nothing or an error, as no process has the other side open any more.
    while let Ok(n @ 1..) = terminal.read(&mut chunk) {
        asked.extend_from_slice(&chunk[..n]);
        if asked.trim_ascii_end().ends_with(b":")
            && let Some(password) = password.take()
        {
            let _ = terminal.write_all(password.expose().as_bytes()).and_then(|()| terminal.write_all(b"\n"));
        }
    }
}

/// The disk shares in the table `smbutil view` writes: a share a line, its name filled up with spaces to the width of
/// the column, then its type and a comment. A longer name runs into its type.
fn disk_shares(table: &[u8]) -> Vec<ShareName> {
    /// The bytes the name's column is wide.
    const NAME_WIDTH: usize = 48;
    /// The type of a disk share, as wide as its column.
    const DISK: &[u8] = b"Disk    ";
    const OTHER_TYPES: [&[u8]; 4] = [b"Printer ", b"Pipe    ", b"Comm    ", b"Unknown "];
    let name = |line: &[u8]| {
        let (_, rest) = line.split_at_checked(NAME_WIDTH)?;
        let end = NAME_WIDTH + rest.windows(DISK.len()).position(|part| part == DISK)?;
        // "Disk" further on is a word of the comment.
        if line[NAME_WIDTH - 1] == b' ' && OTHER_TYPES.iter().any(|other| rest.starts_with(other)) {
            return None;
        }
        ShareName::new(&composed(String::from_utf8_lossy(&line[..end]).trim_end()))
    };
    table.split(|&byte| byte == b'\n').filter_map(name).collect()
}

/// `name` with its umlauts and accents as one character each, as servers and keyboards write them; `smbutil` takes
/// them apart.
fn composed(name: &str) -> String {
    autoreleasepool(|_| NSString::from_str(name).precomposedStringWithCanonicalMapping().to_string())
}
