//! Git status of the shown folder, only while the setting `git_status` is on (off: git is never started):
//! `git status` runs on a worker after every load, refresh and watcher change (one run at a time; changes during a
//! run start one more afterwards). Inside a repository it colors the names in every view, fills the Git column and
//! puts the branch into the status bar.

use super::FileList;
use super::receive::Async;
use crate::shared::Shared;
use crate::theme::Palette;
use filemar_core::git::{self, FolderStatus, GitState};
use gpui::{App, Rgba, rgb};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct GitView {
    /// Status of `folder` (None: not in a repository, git is not installed, or the setting is off).
    status: Option<(PathBuf, FolderStatus)>,
    /// The setting as this list last saw it (a change in the settings starts or drops the status).
    on: bool,
    running: bool,
    again: bool,
}

impl FileList {
    /// Reads the Git status of the shown folder in the background, if the setting is on.
    pub(super) fn fetch_git(&mut self, cx: &App) {
        self.git.on = Shared::get(cx).settings.git_status;
        if !self.git.on || self.is_read_only() || self.search.is_some() {
            self.git.status = None;
            self.git.again = false;
            return;
        }
        if self.git.running {
            self.git.again = true;
            return;
        }
        self.git.running = true;
        let (platform, folder, send) = (self.platform, self.folder.clone(), self.sender());
        let _ = std::thread::Builder::new().name("git-status".into()).spawn(move || {
            let status = read_status(platform, &folder);
            send(Async::Git(folder, status));
        });
    }

    /// Follows the setting (called while painting): switched on, the status is read; switched off, it is dropped.
    pub(super) fn sync_git(&mut self, cx: &App) {
        if Shared::get(cx).settings.git_status != self.git.on {
            self.fetch_git(cx);
        }
    }

    pub(super) fn receive_git(&mut self, folder: PathBuf, status: Option<FolderStatus>, cx: &App) {
        self.git.running = false;
        if folder == self.folder && self.git.on {
            self.git.status = status.map(|s| (folder, s));
        }
        if std::mem::take(&mut self.git.again) {
            self.fetch_git(cx);
        }
    }

    /// The Git status of the shown folder, if it lies in a repository.
    pub(super) fn git_status(&self) -> Option<&FolderStatus> {
        self.git.status.as_ref().filter(|(f, _)| *f == self.folder).map(|(_, s)| s)
    }

    pub(super) fn git_state(&self, item: u32) -> Option<GitState> {
        self.git_status()?.state(self.listing.name(item as usize))
    }

    /// Color of an item's name inside a repository: its state, or "tracked" for an unchanged item; `None` outside
    /// a repository (and for the `.git` folder itself).
    pub(super) fn name_color(&self, item: u32, p: &Palette) -> Option<Rgba> {
        let status = self.git_status()?;
        let name = self.listing.name(item as usize);
        match status.state(name) {
            Some(state) => Some(color(state, p, super::paint::ERROR)),
            None if name == ".git" => None,
            None => Some(if p.dark { rgb(0x7FB2F0) } else { rgb(0x1F5FAF) }),
        }
    }
}

fn read_status(platform: &'static dyn filemar_platform::Platform, folder: &std::path::Path) -> Option<FolderStatus> {
    let run =
        |args: &[&str], env: &[(&str, &str)], accepted: &[i32]| match platform.run_output("git", args, env, folder) {
            Ok((Some(code), output)) if accepted.contains(&code) => Some(output),
            _ => None,
        };
    let ignore_case = platform.path_case() == filemar_core::paths::PathCase::Insensitive;
    git::read_status(folder, ignore_case, &run)
}

/// Color of a state (name and letter in the Git column), readable on light and dark themes.
pub(super) fn color(state: GitState, p: &Palette, error: Rgba) -> Rgba {
    match (state, p.dark) {
        (GitState::Modified, true) => rgb(0xE2C08D),
        (GitState::Modified, false) => rgb(0x9A6700),
        (GitState::Added | GitState::Untracked, true) => rgb(0x73C991),
        (GitState::Added | GitState::Untracked, false) => rgb(0x1A7F37),
        (GitState::Renamed, _) => p.accent,
        (GitState::Deleted | GitState::Conflicted, true) => rgb(0xF14C4C),
        (GitState::Deleted | GitState::Conflicted, false) => error,
        (GitState::Ignored, _) => p.text_tertiary,
    }
}
