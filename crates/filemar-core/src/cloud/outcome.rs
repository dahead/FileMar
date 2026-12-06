//! How an rsync run of a pair ended: the outcome kept as the pair's last run, the reasons a run fails (read from
//! rsync's error output where it ends), and what keeps a pair from running at all. Worded by `Display` where they
//! are shown.

use super::rsync::SyncRemote;
use filemar_fs::path::HostName;
use filemar_fs::time::{self, Timestamp};
use filemar_i18n::{t, tf};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::path::PathBuf;

/// What a pair lacks before it can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairProblem {
    NoLocalFolder,
    NoRemote,
}

impl PairProblem {
    /// The message id of the problem's text.
    pub fn message_id(self) -> &'static str {
        match self {
            PairProblem::NoLocalFolder => filemar_i18n::tr_mark!("cloud.pair_needs_local"),
            PairProblem::NoRemote => filemar_i18n::tr_mark!("cloud.pair_needs_remote"),
        }
    }
}

impl fmt::Display for PairProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(t(self.message_id()))
    }
}

/// Why a run failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncFailure {
    /// The program could not be started, or its output not read: the system's words.
    Program { program: PathBuf, error: String },
    /// ssh refused the login on `host`: filemar asks for no password, the server needs a key.
    NeedsSshKey {
        #[serde(with = "host_text")]
        host: HostName,
    },
    /// rsync ended with `code` (`None`: it was stopped by a signal) and the lines of its error output that say why
    /// (empty when it said nothing).
    Exit { code: Option<i32>, lines: Vec<String> },
}

impl SyncFailure {
    /// Reads rsync's error output `stderr` after it ended with `code` on a pair whose other side is `remote`: ssh's
    /// refused login is [`SyncFailure::NeedsSshKey`], else rsync's last telling lines.
    pub fn of_exit(remote: Option<&SyncRemote>, code: Option<i32>, stderr: &str) -> SyncFailure {
        let refused = ["Permission denied", "Host key verification failed", "Too many authentication failures"];
        if let Some(host) = remote.and_then(SyncRemote::host)
            && refused.iter().any(|r| stderr.contains(r))
        {
            return SyncFailure::NeedsSshKey { host: host.clone() };
        }
        // rsync's own follow-up lines ("connection unexpectedly closed", "rsync error: … (code 255)") only repeat
        // that something failed; the lines before them say what.
        let all: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let noise = |l: &&str| l.starts_with("rsync error:") || l.starts_with("rsync: connection unexpectedly closed");
        let telling: Vec<&str> = all.iter().copied().filter(|l| !noise(l)).collect();
        let lines = if telling.is_empty() { all } else { telling };
        let lines = lines[lines.len().saturating_sub(3)..].iter().map(|l| (*l).to_owned()).collect();
        SyncFailure::Exit { code, lines }
    }
}

impl fmt::Display for SyncFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncFailure::Program { program, error } => write!(f, "{}: {error}", program.display()),
            SyncFailure::NeedsSshKey { host } => f.write_str(&tf!("cloud.needs_ssh_key", host)),
            SyncFailure::Exit { code, lines } if lines.is_empty() => {
                f.write_str(&tf!("cloud.rsync_exit_code", code.unwrap_or(-1)))
            }
            SyncFailure::Exit { lines, .. } => f.write_str(&lines.join("\n")),
        }
    }
}

impl std::error::Error for SyncFailure {}

/// How a run ended.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncOutcome {
    #[default]
    Done,
    Cancelled,
    Failed(SyncFailure),
}

/// The last run of a pair (session state, `Session.sync_runs`). Older versions stored `ok` and `message`
/// instead of the outcome; such a run reads with the message as rsync's lines.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredRun")]
pub struct SyncRun {
    /// When the run ended; unknown when the file does not say.
    #[serde(with = "time::zero_unknown")]
    pub at: Option<Timestamp>,
    pub outcome: SyncOutcome,
}

/// A stored run of this or an older version.
#[derive(Deserialize)]
#[serde(default)]
struct StoredRun {
    #[serde(with = "time::zero_unknown")]
    at: Option<Timestamp>,
    outcome: Option<SyncOutcome>,
    ok: bool,
    message: String,
}

impl Default for StoredRun {
    fn default() -> Self {
        // Neither form says how it ended: done, as a run without a message was.
        StoredRun { at: None, outcome: None, ok: true, message: String::new() }
    }
}

impl From<StoredRun> for SyncRun {
    fn from(stored: StoredRun) -> Self {
        let outcome = match stored.outcome {
            Some(outcome) => outcome,
            None if stored.ok => SyncOutcome::Done,
            None => SyncOutcome::Failed(SyncFailure::Exit {
                code: None,
                lines: stored.message.lines().map(str::to_owned).collect(),
            }),
        };
        SyncRun { at: stored.at, outcome }
    }
}

/// A host name stored as its text.
mod host_text {
    use super::*;

    pub(super) fn serialize<S: Serializer>(host: &HostName, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(host)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<HostName, D::Error> {
        HostName::new(&String::deserialize(d)?).ok_or_else(|| serde::de::Error::custom("empty host name"))
    }
}
