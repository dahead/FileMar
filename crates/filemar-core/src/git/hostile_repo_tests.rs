//! Repositories whose own configuration names a program to run: showing such a folder (an extracted archive, a
//! download) must start none of them. Each test builds one of the three repositories found in the review of
//! 2026-11-12 with the real git, reads its state the way filemar does and looks for the file the program would
//! have written.

use super::FolderStatus;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Reads the state as filemar does, running git directly.
fn read_status(repo: &Path) -> Option<FolderStatus> {
    let run = |args: &[&str], env: &[(&str, &str)], accepted: &[i32]| {
        let out = Command::new("git").args(args).envs(env.iter().copied()).current_dir(repo).output().ok()?;
        out.status.code().filter(|c| accepted.contains(c)).map(|_| out.stdout)
    };
    super::read_status(repo, false, &run)
}

struct Scratch {
    dir: PathBuf,
    repo: PathBuf,
    /// Written by the program the repository's configuration names.
    marker: PathBuf,
    /// That program: a script that writes `marker` and fails at once (it must never wait for input: a program
    /// that outlives git would keep the test waiting).
    program: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn git(repo: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(repo)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    assert!(done.is_ok_and(|s| s.success()), "git {args:?}");
}

/// A repository with one committed file, `a.txt`; `None` where there is no git (or no `sh` for the program).
fn scratch(name: &str) -> Option<Scratch> {
    if cfg!(windows) || Command::new("git").arg("--version").stdout(Stdio::null()).status().is_err() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("filemar-git-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let (marker, program) = (dir.join("ran"), dir.join("program.sh"));
    std::fs::write(&program, format!("#!/bin/sh\necho ran > '{}'\nexit 1\n", marker.display())).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    git(&repo, &["init", "-q", "-b", "main", "."]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-q", "-m", "one"]);
    Some(Scratch { dir, repo, marker, program })
}

fn program(s: &Scratch) -> String {
    s.program.to_string_lossy().into_owned()
}

#[test]
fn a_file_system_monitor_of_the_repository_is_not_started() {
    let Some(s) = scratch("fsmonitor") else { return };
    git(&s.repo, &["config", "core.fsmonitor", &program(&s)]);
    let status = read_status(&s.repo);
    assert!(!s.marker.exists(), "core.fsmonitor of the repository was started");
    assert!(status.is_some(), "the state is still read");
}

#[test]
fn a_filter_of_the_repository_is_not_started() {
    let Some(s) = scratch("filter") else { return };
    std::fs::write(s.repo.join(".gitattributes"), "*.txt filter=evil\n").unwrap();
    git(&s.repo, &["config", "filter.evil.clean", &program(&s)]);
    git(&s.repo, &["config", "filter.evil.process", &program(&s)]);
    git(&s.repo, &["config", "filter.evil.required", "true"]);
    // The same content with another time than the index knows: git has to read the file to compare it, and
    // reading goes through the clean filter. (Another size would count as changed without a look.)
    let file = std::fs::OpenOptions::new().write(true).open(s.repo.join("a.txt")).unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(120)).unwrap();
    drop(file);
    let status = read_status(&s.repo);
    assert!(!s.marker.exists(), "filter.evil.clean of the repository was started");
    assert!(status.is_some(), "the state is still read");
}

#[test]
fn a_missing_object_is_not_fetched() {
    let Some(s) = scratch("promisor") else { return };
    git(&s.repo, &["config", "core.sshCommand", &program(&s)]);
    git(&s.repo, &["config", "remote.origin.url", "ssh://example.invalid/repo.git"]);
    git(&s.repo, &["config", "remote.origin.promisor", "true"]);
    git(&s.repo, &["config", "remote.origin.partialclonefilter", "blob:none"]);
    git(&s.repo, &["config", "extensions.partialClone", "origin"]);
    // The commit's tree is gone: comparing the index with HEAD needs it, and a partial clone fetches what it misses.
    let tree = Command::new("git").args(["rev-parse", "HEAD^{tree}"]).current_dir(&s.repo).output().unwrap();
    let tree = String::from_utf8_lossy(&tree.stdout).trim().to_owned();
    std::fs::remove_file(s.repo.join(".git/objects").join(&tree[..2]).join(&tree[2..])).unwrap();
    let _ = read_status(&s.repo);
    assert!(!s.marker.exists(), "core.sshCommand of the repository was started");
}
