//! rsync sync pairs: the pair as stored in the settings, the arguments of a run, and the parsers of rsync's output
//! (`--info=progress2` lines while it runs, `--itemize-changes` lines of a dry run for the preview).

use filemar_fs::time::{self, Timestamp};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Which way a pair copies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Local folder -> remote.
    #[default]
    Upload,
    /// Remote -> local folder.
    Download,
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
    /// The local folder.
    pub local: String,
    /// `user@host:/path` (over ssh) or another local folder.
    pub remote: String,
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
            local: String::new(),
            remote: String::new(),
            direction: Direction::Upload,
            delete: false,
            excludes: Vec::new(),
        }
    }
}

/// The last run of a pair (session state, `Session.sync_runs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncRun {
    /// When the run ended; unknown when the file does not say.
    #[serde(with = "time::zero_unknown")]
    pub at: Option<Timestamp>,
    pub ok: bool,
    /// rsync's error text when it failed.
    pub message: String,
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
    /// `C:\data\x` -> `/cygdrive/c/data/x` (Cygwin) or `/c/data/x` (MSYS); other paths unchanged.
    pub fn local(self, path: &str) -> String {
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

/// Whether `remote` names a folder on another computer (`host:path`, `user@host:path`, `rsync://`), not a local
/// one (a Windows drive letter `C:\x` is local).
pub fn is_remote(remote: &str) -> bool {
    if remote.starts_with("rsync://") {
        return true;
    }
    let Some((host, _)) = remote.split_once(':') else { return false };
    !(host.len() == 1 && host.as_bytes()[0].is_ascii_alphabetic()) && !host.contains(['/', '\\'])
}

impl SyncPair {
    /// The display name: the name, else the local folder's name.
    pub fn title(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.trim().to_owned();
        }
        filemar_fs::path::name_of(Path::new(&self.local)).into_owned()
    }

    /// The arguments of a run. Folders end with `/` so their contents are copied, not the folder into itself. ssh
    /// never asks for a password (`BatchMode=yes`).
    pub fn arguments(&self, mode: RunMode, flavor: RsyncPathFlavor) -> Vec<String> {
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
        if is_remote(&self.remote) {
            // A connection that stalls ends after 45 s: rsync's ssh holds the job (and a cancel) until then.
            let ssh = "ssh -o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=15 -o ServerAliveCountMax=3";
            args.extend(["-e".into(), ssh.into()]);
        }
        let local = with_slash(&flavor.local(&self.local));
        let remote = if is_remote(&self.remote) { self.remote.clone() } else { flavor.local(&self.remote) };
        let remote = with_slash(&remote);
        match self.direction {
            Direction::Upload => args.extend([local, remote]),
            Direction::Download => args.extend([remote, local]),
        }
        args
    }

    /// What is missing before the pair can run (message id), `None` when it is complete.
    pub fn problem(&self) -> Option<&'static str> {
        if self.local.trim().is_empty() {
            Some(filemar_i18n::tr_mark!("cloud.pair_needs_local"))
        } else if self.remote.trim().is_empty() {
            Some(filemar_i18n::tr_mark!("cloud.pair_needs_remote"))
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
