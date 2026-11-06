//! Git status of the shown folder: `git status` runs on a worker after every load, refresh and watcher change (one
//! run at a time; changes during a run start one more afterwards). Shown as the Git column and the branch in the
//! status bar, only inside a repository.

use super::{Async, FileList};
use egui::Color32;
use filemar_core::git::{self, FolderStatus, GitState};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct GitView {
    /// Status of `folder` (None: not in a repository, or git is not installed).
    status: Option<(PathBuf, FolderStatus)>,
    running: bool,
    again: bool,
}

impl FileList {
    /// Reads the Git status of the shown folder in the background.
    pub(super) fn fetch_git(&mut self) {
        if self.is_read_only() || self.search.is_some() {
            self.git.status = None;
            return;
        }
        if self.git.running {
            self.git.again = true;
            return;
        }
        self.git.running = true;
        let (platform, folder, tx, ctx) = (self.platform, self.folder.clone(), self.async_tx.clone(), self.ctx.clone());
        let _ = std::thread::Builder::new().name("git-status".into()).spawn(move || {
            let status = read_status(platform, &folder);
            if tx.send(Async::Git(folder, status)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(super) fn receive_git(&mut self, folder: PathBuf, status: Option<FolderStatus>) {
        self.git.running = false;
        if folder == self.folder {
            self.git.status = status.map(|s| (folder, s));
        }
        if std::mem::take(&mut self.git.again) {
            self.fetch_git();
        }
    }

    /// The Git status of the shown folder, if it lies in a repository.
    pub(super) fn git_status(&self) -> Option<&FolderStatus> {
        self.git.status.as_ref().filter(|(f, _)| *f == self.folder).map(|(_, s)| s)
    }

    pub(super) fn git_state(&self, item: u32) -> Option<GitState> {
        self.git_status()?.items.get(self.listing.name(item as usize)).copied()
    }
}

fn read_status(platform: &'static dyn filemar_platform::Platform, folder: &std::path::Path) -> Option<FolderStatus> {
    let root = git::find_root(folder, &|p| p.symlink_metadata().is_ok())?;
    let relative = folder.strip_prefix(&root).ok()?;
    let mut prefix = String::new();
    for part in relative.components() {
        prefix.push_str(&part.as_os_str().to_string_lossy());
        prefix.push('/');
    }
    let args = ["-c", "core.quotepath=off", "status", "--porcelain=v1", "-z", "-b", "--ignored", "--", "."];
    let output = platform.run_capture("git", &args, folder).ok()?;
    Some(git::parse_status(&output, &prefix))
}

/// Color of a state's letter in the Git column.
pub(super) fn color(state: GitState, p: &crate::theme::Palette, error: Color32) -> Color32 {
    match state {
        GitState::Modified => Color32::from_rgb(0xD2, 0x99, 0x22),
        GitState::Added | GitState::Untracked => Color32::from_rgb(0x3C, 0xA0, 0x5A),
        GitState::Renamed => p.accent,
        GitState::Deleted | GitState::Conflicted => error,
        GitState::Ignored => p.text_tertiary,
    }
}
