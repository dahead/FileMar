//! rsync sync pairs: the pair as stored in the settings, the arguments of a run, and the parsers of rsync's output
//! (`--info=progress2` lines while it runs, `--itemize-changes` lines of a dry run for the preview).

use serde::{Deserialize, Serialize};

/// Which way a pair copies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Local folder -> remote.
    #[default]
    Upload,
    /// Remote -> local folder.
    Download,
}

/// One rsync sync pair (`Settings.cloud.rsync.pairs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncPair {
    /// Stable id (`ids::new_id`), used in [`super::CloudId::rsync`].
    pub id: String,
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

/// The last run of a pair (session state, `Session.sync_runs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncRun {
    /// Unix seconds of the end.
    pub at: i64,
    pub ok: bool,
    /// rsync's error text when it failed.
    pub message: String,
}

/// How the rsync program found writes local Windows paths: cwRsync is a Cygwin build (`/cygdrive/c/x`), MSYS2's
/// rsync takes `/c/x`; elsewhere paths are used as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathStyle {
    #[default]
    Native,
    Cygwin,
    Msys,
}

impl PathStyle {
    /// `C:\data\x` -> `/cygdrive/c/data/x` (Cygwin) or `/c/data/x` (MSYS); other paths unchanged.
    pub fn local(self, path: &str) -> String {
        let bytes = path.as_bytes();
        let drive = bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic();
        if self == PathStyle::Native || !drive {
            return path.to_owned();
        }
        let letter = (bytes[0] as char).to_ascii_lowercase();
        let rest = path[2..].replace('\\', "/");
        let rest = rest.trim_start_matches('/');
        let prefix = if self == PathStyle::Cygwin { "/cygdrive/" } else { "/" };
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
        let local = self.local.trim_end_matches(['/', '\\']);
        local.rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).unwrap_or(local).to_owned()
    }

    /// The arguments of a run (`dry_run`: the preview with `--itemize-changes`). Folders end with `/` so their
    /// contents are copied, not the folder into itself. ssh never asks for a password (`BatchMode=yes`).
    pub fn arguments(&self, dry_run: bool, style: PathStyle) -> Vec<String> {
        let mut args: Vec<String> = vec!["-a".into(), "--partial".into(), "--no-human-readable".into()];
        if dry_run {
            args.extend(["--dry-run".into(), "--itemize-changes".into()]);
        } else {
            args.push("--info=progress2".into());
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
        let local = with_slash(&style.local(&self.local));
        let remote = if is_remote(&self.remote) { self.remote.clone() } else { style.local(&self.remote) };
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
            Some(crate::tr_mark!("cloud.pair_needs_local"))
        } else if self.remote.trim().is_empty() {
            Some(crate::tr_mark!("cloud.pair_needs_remote"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines() {
        let p = parse_progress("      1,234,567  45%   10.00MB/s    0:00:12 (xfr#3, to-chk=10/20)").unwrap();
        assert_eq!(p, Progress { bytes: 1_234_567, percent: 45, files: 3 });
        let p = parse_progress("         32768 100%    0.00kB/s    0:00:00 (xfr#0, ir-chk=1000/1001)").unwrap();
        assert_eq!((p.bytes, p.percent, p.files), (32768, 100, 0));
        let p = parse_progress("        3000000B  99% 2967232000B/s    0:00:00 (xfr#1, to-chk=2/4)").unwrap();
        assert_eq!(p, Progress { bytes: 3_000_000, percent: 99, files: 1 });
        assert_eq!(parse_progress("B 5%"), None);
        assert_eq!(parse_progress("sending incremental file list"), None);
        assert_eq!(parse_progress("docs/readme.txt"), None);
        assert_eq!(parse_progress(""), None);
    }

    #[test]
    fn dry_run_counts() {
        let out = "sending incremental file list\n.d..t...... ./\n<f+++++++++ a.txt\n<f.st...... b.txt\n\
                   cd+++++++++ sub/\n>f+++++++++ sub/c.txt\n*deleting   old.txt\n*deleting   gone/\n\n\
                   sent 1 bytes  received 2 bytes\n";
        assert_eq!(parse_dry_run(out), DryRun { send: 3, delete: 2 });
    }

    #[test]
    fn remote_or_local() {
        assert!(is_remote("alice@host:/srv/site"));
        assert!(is_remote("host:backup"));
        assert!(is_remote("rsync://host/module"));
        assert!(!is_remote("/mnt/backup"));
        assert!(!is_remote("C:\\backup"));
        assert!(!is_remote("./a:b"));
    }

    #[test]
    fn windows_paths_for_cygwin_and_msys() {
        assert_eq!(PathStyle::Cygwin.local("C:\\Users\\a b\\x"), "/cygdrive/c/Users/a b/x");
        assert_eq!(PathStyle::Msys.local("d:\\"), "/d/");
        assert_eq!(PathStyle::Native.local("C:\\x"), "C:\\x");
        assert_eq!(PathStyle::Cygwin.local("/home/a"), "/home/a");
    }

    #[test]
    fn arguments_of_a_run() {
        let pair = SyncPair {
            local: "/home/a/site".into(),
            remote: "a@web:/srv/site".into(),
            delete: true,
            excludes: vec!["*.tmp".into(), " ".into()],
            ..Default::default()
        };
        let args = pair.arguments(false, PathStyle::Native);
        assert!(args.contains(&"--delete".into()) && args.contains(&"--exclude=*.tmp".into()));
        assert!(args.contains(&"--info=progress2".into()));
        assert_eq!(args[args.len() - 2..], ["/home/a/site/".to_owned(), "a@web:/srv/site/".to_owned()]);
        assert!(args.iter().any(|a| a.contains("BatchMode=yes")));
        let down = SyncPair { direction: Direction::Download, remote: "/mnt/b".into(), ..pair };
        let args = down.arguments(true, PathStyle::Native);
        assert!(args.contains(&"--dry-run".into()) && !args.iter().any(|a| a.contains("ssh")));
        assert_eq!(args[args.len() - 2..], ["/mnt/b/".to_owned(), "/home/a/site/".to_owned()]);
    }

    #[test]
    fn titles_and_problems() {
        let pair = SyncPair { local: "/home/a/site/".into(), ..Default::default() };
        assert_eq!(pair.title(), "site");
        assert_eq!(pair.problem(), Some("cloud.pair_needs_remote"));
        assert_eq!(SyncPair { name: " Web ".into(), ..pair }.title(), "Web");
        assert_eq!(SyncPair::default().problem(), Some("cloud.pair_needs_local"));
    }
}
