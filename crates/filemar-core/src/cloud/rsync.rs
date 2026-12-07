//! rsync sync pairs: the pair as stored in the settings, the arguments of a run, and the parsers of rsync's output
//! (`--info=progress2` lines while it runs, `--itemize-changes` lines of a dry run for the preview).

use super::outcome::PairProblem;
use filemar_fs::path::{HostName, LocalPath, UserName};
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Which way a pair copies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Local folder -> remote.
    #[default]
    Upload,
    /// Remote -> local folder.
    Download,
}

impl Choice for Direction {
    const ALL: &'static [Self] = &[Direction::Upload, Direction::Download];

    fn label(self) -> &'static str {
        match self {
            Direction::Upload => tr_mark!("cloud.upload"),
            Direction::Download => tr_mark!("cloud.download"),
        }
    }
}

filemar_fs::uid_type!(
    /// An rsync pair's id: stays the same when the pair is edited (its entry in the navigation pane, its last run).
    pub SyncPairId
);

/// One rsync sync pair (`Settings.cloud.rsync.pairs`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncPair {
    /// A pair read without one gets a new id.
    pub id: SyncPairId,
    pub name: String,
    /// The local folder; `None` (stored as `""`): not chosen yet.
    #[serde(with = "crate::store::text::optional_path")]
    pub local: Option<LocalPath>,
    /// Where the copies go or come from; `None` (stored as `""`): not entered yet.
    #[serde(with = "crate::store::text::optional")]
    pub remote: Option<SyncRemote>,
    pub direction: Direction,
    /// `--delete`: what is gone on the source is deleted on the target.
    pub delete: bool,
    /// `--exclude` patterns, one per entry.
    pub excludes: Vec<String>,
}

impl Default for SyncPair {
    /// A new pair (with a new id) with nothing set.
    fn default() -> Self {
        Self {
            id: SyncPairId::new(),
            name: String::new(),
            local: None,
            remote: None,
            direction: Direction::Upload,
            delete: false,
            excludes: Vec::new(),
        }
    }
}

/// Whether a run only previews what it would change (`--dry-run --itemize-changes`) or copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunMode {
    Preview,
    Run,
}

/// How the rsync program found writes local Windows paths: cwRsync is a Cygwin build (`/cygdrive/c/x`), MSYS2's
/// rsync takes `/c/x`; elsewhere paths are used as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RsyncPathFlavor {
    #[default]
    Native,
    Cygwin,
    Msys,
}

impl RsyncPathFlavor {
    /// `C:\data\x` -> `/cygdrive/c/data/x` (Cygwin) or `/c/data/x` (MSYS); other paths unchanged: the text rsync
    /// gets for a local folder.
    pub fn local(self, path: &LocalPath) -> String {
        let path = path.to_string_lossy();
        let path = path.as_ref();
        let bytes = path.as_bytes();
        let drive = bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic();
        if self == RsyncPathFlavor::Native || !drive {
            return path.to_owned();
        }
        let letter = (bytes[0] as char).to_ascii_lowercase();
        let rest = path[2..].replace('\\', "/");
        let rest = rest.trim_start_matches('/');
        let prefix = if self == RsyncPathFlavor::Cygwin { "/cygdrive/" } else { "/" };
        format!("{prefix}{letter}/{rest}")
    }
}

/// One side of a pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PairSide {
    Local(LocalPath),
    Remote(SyncRemote),
}

impl fmt::Display for PairSide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PairSide::Local(path) => write!(f, "{}", path.display()),
            PairSide::Remote(remote) => remote.fmt(f),
        }
    }
}

/// A pair's sides in the order the copies go; `None`: not entered yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncRoute {
    pub from: Option<PairSide>,
    pub to: Option<PairSide>,
}

impl SyncRoute {
    /// The side as shown; empty while it is missing.
    pub fn side(side: Option<&PairSide>) -> String {
        side.map(ToString::to_string).unwrap_or_default()
    }
}

/// `from → to`, a missing side empty.
impl fmt::Display for SyncRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} → {}", SyncRoute::side(self.from.as_ref()), SyncRoute::side(self.to.as_ref()))
    }
}

/// The other side of a pair: a folder on another computer (over ssh or from an rsync daemon) or another local
/// folder. Stored as rsync writes it: `[user@]host:path`, `rsync://[user@]host[:port]/module/path` or the path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncRemote {
    /// `[user@]host:path` over ssh; the path as the server's shell reads it (relative to the home folder unless it
    /// starts with `/`).
    Ssh { user: Option<UserName>, host: HostName, path: String },
    /// `rsync://[user@]host[:port]/module/path` from an rsync daemon.
    Daemon { user: Option<UserName>, host: HostName, port: Option<u16>, path: String },
    /// Another folder on this computer (a second disk, a mounted share).
    Local(LocalPath),
}

/// Why typed text names no other side of a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncRemoteError {
    Empty,
    /// `host:` or `rsync://` without a server name.
    NoHost,
}

impl fmt::Display for SyncRemoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SyncRemoteError::Empty => "no folder given",
            SyncRemoteError::NoHost => "no server name",
        })
    }
}

impl std::error::Error for SyncRemoteError {}

const DAEMON_SCHEME: &str = "rsync://";

impl SyncRemote {
    /// Whether the other side is on another computer (rsync reaches it over ssh or the daemon protocol).
    pub fn is_remote(&self) -> bool {
        match self {
            SyncRemote::Ssh { .. } | SyncRemote::Daemon { .. } => true,
            SyncRemote::Local(_) => false,
        }
    }

    /// The server; `None` for a local folder.
    pub fn host(&self) -> Option<&HostName> {
        match self {
            SyncRemote::Ssh { host, .. } | SyncRemote::Daemon { host, .. } => Some(host),
            SyncRemote::Local(_) => None,
        }
    }

    /// The text rsync gets for this side.
    fn argument(&self, flavor: RsyncPathFlavor) -> String {
        match self {
            SyncRemote::Ssh { .. } | SyncRemote::Daemon { .. } => self.to_string(),
            SyncRemote::Local(path) => flavor.local(path),
        }
    }
}

/// `user@host` (or `host`) split into its parts; `None` without a host.
fn user_host(text: &str) -> Option<(Option<UserName>, HostName)> {
    match text.rsplit_once('@') {
        Some((user, host)) => Some((UserName::new(user), HostName::new(host)?)),
        None => Some((None, HostName::new(text)?)),
    }
}

impl FromStr for SyncRemote {
    type Err = SyncRemoteError;

    /// The other side as typed or stored, read as rsync reads it: `rsync://…` from a daemon, `host:path` (not a
    /// drive letter, no `/` or `\` before the `:`) over ssh, anything else a local folder.
    fn from_str(text: &str) -> Result<SyncRemote, SyncRemoteError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(SyncRemoteError::Empty);
        }
        if let Some(rest) = text.get(..DAEMON_SCHEME.len()).filter(|s| s.eq_ignore_ascii_case(DAEMON_SCHEME)) {
            let rest = &text[rest.len()..];
            let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
            let (authority, port) = match authority.rsplit_once(':') {
                Some((a, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
                    (a, port.parse().ok())
                }
                _ => (authority, None),
            };
            let (user, host) = user_host(authority).ok_or(SyncRemoteError::NoHost)?;
            return Ok(SyncRemote::Daemon { user, host, port, path: path.to_owned() });
        }
        if let Some((authority, path)) = text.split_once(':') {
            let drive = authority.len() == 1 && authority.as_bytes()[0].is_ascii_alphabetic();
            if !drive && !authority.contains(['/', '\\']) {
                let (user, host) = user_host(authority).ok_or(SyncRemoteError::NoHost)?;
                return Ok(SyncRemote::Ssh { user, host, path: path.to_owned() });
            }
        }
        Ok(SyncRemote::Local(LocalPath::stored(text)))
    }
}

impl fmt::Display for SyncRemote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let user = |f: &mut fmt::Formatter<'_>, user: &Option<UserName>| match user {
            Some(user) => write!(f, "{user}@"),
            None => Ok(()),
        };
        match self {
            SyncRemote::Ssh { user: u, host, path } => {
                user(f, u)?;
                write!(f, "{host}:{path}")
            }
            SyncRemote::Daemon { user: u, host, port, path } => {
                f.write_str(DAEMON_SCHEME)?;
                user(f, u)?;
                write!(f, "{host}")?;
                if let Some(port) = port {
                    write!(f, ":{port}")?;
                }
                write!(f, "/{path}")
            }
            SyncRemote::Local(path) => write!(f, "{}", path.display()),
        }
    }
}

impl SyncPair {
    /// The display name: the name, else the local folder's name.
    pub fn title(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.trim().to_owned();
        }
        self.local.as_deref().map(|p| filemar_fs::path::name_of(p).into_owned()).unwrap_or_default()
    }

    /// The two sides in the order the copies go.
    pub fn route(&self) -> SyncRoute {
        let local = self.local.clone().map(PairSide::Local);
        let remote = self.remote.clone().map(PairSide::Remote);
        match self.direction {
            Direction::Upload => SyncRoute { from: local, to: remote },
            Direction::Download => SyncRoute { from: remote, to: local },
        }
    }

    /// The arguments of a run; `None` while a side is missing ([`SyncPair::problem`]). Folders end with `/` so their
    /// contents are copied, not the folder into itself. ssh never asks for a password (`BatchMode=yes`).
    pub fn arguments(&self, mode: RunMode, flavor: RsyncPathFlavor) -> Option<Vec<String>> {
        let (local, remote) = (self.local.as_ref()?, self.remote.as_ref()?);
        let mut args: Vec<String> = vec!["-a".into(), "--partial".into(), "--no-human-readable".into()];
        match mode {
            RunMode::Preview => args.extend(["--dry-run".into(), "--itemize-changes".into()]),
            RunMode::Run => args.push("--info=progress2".into()),
        }
        if self.delete {
            args.push("--delete".into());
        }
        for pattern in self.excludes.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
            args.push(format!("--exclude={pattern}"));
        }
        if remote.is_remote() {
            // A connection that stalls ends after 45 s: rsync's ssh holds the job (and a cancel) until then.
            let ssh = "ssh -o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=15 -o ServerAliveCountMax=3";
            args.extend(["-e".into(), ssh.into()]);
        }
        let local = with_slash(&flavor.local(local));
        let remote = with_slash(&remote.argument(flavor));
        match self.direction {
            Direction::Upload => args.extend([local, remote]),
            Direction::Download => args.extend([remote, local]),
        }
        Some(args)
    }

    /// What is missing before the pair can run, `None` when it is complete.
    pub fn problem(&self) -> Option<PairProblem> {
        if self.local.is_none() {
            Some(PairProblem::NoLocalFolder)
        } else if self.remote.is_none() {
            Some(PairProblem::NoRemote)
        } else {
            None
        }
    }
}

fn with_slash(path: &str) -> String {
    let path = path.trim();
    if path.ends_with('/') || path.ends_with('\\') { path.to_owned() } else { format!("{path}/") }
}

/// One `--info=progress2` line: `  1,234,567  45%  10.00MB/s  0:00:12 (xfr#3, to-chk=10/20)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Bytes sent so far.
    pub bytes: u64,
    pub percent: u8,
    /// Files sent so far (`xfr#`).
    pub files: u64,
}

/// Parses a progress line; `None` for other output (file names, errors). rsync separates the lines with `\r`.
pub fn parse_progress(line: &str) -> Option<Progress> {
    let mut words = line.split_whitespace();
    // rsync 3.4+ ends the plain number with "B".
    let bytes = words.next()?;
    let bytes = bytes.strip_suffix('B').unwrap_or(bytes);
    if bytes.is_empty() || !bytes.bytes().all(|b| b.is_ascii_digit() || b == b',' || b == b'.') {
        return None;
    }
    let bytes = bytes.bytes().filter(u8::is_ascii_digit).fold(0u64, |n, d| n * 10 + u64::from(d - b'0'));
    let percent = words.next()?.strip_suffix('%')?.parse::<u8>().ok()?.min(100);
    let files = line
        .split_once("xfr#")
        .and_then(|(_, r)| r.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    Some(Progress { bytes, percent, files })
}

/// What a dry run would do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DryRun {
    /// Files that would be sent.
    pub send: u64,
    /// Items that would be deleted on the target.
    pub delete: u64,
}

/// Counts `--itemize-changes` lines: `<f…` / `>f…` send a file, `*deleting` deletes; folders created and
/// attribute-only changes are not counted.
pub fn parse_dry_run(output: &str) -> DryRun {
    let mut counts = DryRun::default();
    for line in output.lines() {
        let b = line.as_bytes();
        if line.starts_with("*deleting") {
            counts.delete += 1;
        } else if b.len() > 2 && matches!(b[0], b'<' | b'>') && b[1] == b'f' {
            counts.send += 1;
        }
    }
    counts
}
