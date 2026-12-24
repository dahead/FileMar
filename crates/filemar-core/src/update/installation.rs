//! The copy of filemar an update replaces ([`Installation`]): the program file, or on macOS the whole `filemar.app`,
//! as its signature covers everything in it. The running copy becomes `<name>.old-<pid>` and the new one takes its
//! place (on Linux in one rename, so there is a program at the path at every moment; on Windows a running program
//! may be renamed but not replaced, and a folder never takes the place of another one). Starting processes remove
//! the leftovers of processes that no longer run ([`Installation::cleanup`]). [`NoSelfUpdate`] says why a copy
//! cannot be replaced.

use super::install::UpdateFile;
use super::release::PackageKind;
use filemar_fs::ids::Pid;
use filemar_i18n::t;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The running copy of filemar and the kind of package that can replace it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    /// What an update replaces: the program file, or the folder `filemar.app`.
    path: PathBuf,
    kind: PackageKind,
}

/// Why this copy of filemar cannot replace itself: it only tells about new versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoSelfUpdate {
    /// A package manager owns the program and updates it.
    PackageManager,
    /// macOS runs a downloaded app from a temporary read-only copy until the user moves it.
    TemporaryCopy,
    /// macOS: a program outside of `filemar.app`, such as a build started from its folder.
    OutsideApp,
    /// The system does not say where the program is.
    UnknownPlace,
}

impl fmt::Display for NoSelfUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NoSelfUpdate::PackageManager => t("prefs.copy_filemar_was_installed"),
            NoSelfUpdate::TemporaryCopy => t("update.app_runs_from_temporary_copy"),
            NoSelfUpdate::OutsideApp => t("update.program_outside_app"),
            NoSelfUpdate::UnknownPlace => t("update.program_place_unknown"),
        })
    }
}

/// How the new copy takes the place of the running one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Swap {
    /// The running program gets a second name (`.old-<pid>`, a hard link), then the new one is renamed over it: one
    /// rename, so there is a program at the path at every moment. Where no hard link can be made, as
    /// [`Swap::TwoRenames`].
    Replace,
    /// The running copy is renamed to `.old-<pid>`, then the new one to its path; in between there is none.
    TwoRenames,
}

impl Installation {
    /// The copy at `path`: the program file, or for [`PackageKind::AppBundle`] the app's folder.
    pub fn new(path: PathBuf, kind: PackageKind) -> Installation {
        Installation { path, kind }
    }

    /// The app the program file `exe` is the main program of; `None` when it lies in none.
    pub fn app_of(exe: &Path) -> Option<Installation> {
        let kind = PackageKind::AppBundle;
        exe.ancestors()
            .find(|folder| folder.extension().is_some_and(|ext| ext == "app") && kind.program_in(folder) == exe)
            .map(|app| Installation::new(app.to_path_buf(), kind))
    }

    /// The package that can replace this copy.
    pub fn kind(&self) -> PackageKind {
        self.kind
    }

    /// The program file to start.
    pub fn program(&self) -> PathBuf {
        self.kind.program_in(&self.path)
    }

    /// The update file `file` of this copy, next to it.
    pub fn file(&self, file: UpdateFile) -> PathBuf {
        file.next_to(&self.path)
    }

    /// Where this process puts the new copy until it is installed.
    pub fn new_copy(&self) -> PathBuf {
        self.file(UpdateFile::New(Pid::current()))
    }

    /// Where the running copy goes while this process installs an update.
    pub fn old_copy(&self) -> PathBuf {
        self.file(UpdateFile::Old(Pid::current()))
    }

    /// Removes the new copy: the update is not wanted any more.
    pub fn discard_new(&self) {
        remove(&self.new_copy());
    }

    /// Puts the new copy ([`Self::new_copy`]) in place; the running one becomes [`Self::old_copy`]. The new one gets
    /// the permissions of the old one (executable bits). On failure the old one stays in place.
    pub fn install(&self) -> io::Result<()> {
        let (path, new, old) = (&self.path, self.new_copy(), self.old_copy());
        remove(&old);
        if let Ok(meta) = fs::metadata(path) {
            fs::set_permissions(&new, meta.permissions())?;
        }
        if self.kind.swap() == Swap::Replace && fs::hard_link(path, &old).is_ok() {
            return fs::rename(&new, path).inspect_err(|_| {
                remove(&old);
            });
        }
        fs::rename(path, &old)?;
        fs::rename(&new, path).inspect_err(|_| {
            let _ = fs::rename(&old, path);
        })
    }

    /// Undoes [`Self::install`] (the new program could not be started): the old copy goes back. With
    /// [`Swap::Replace`] in one rename over the new one; else the new one steps aside first, and returns when the
    /// old one cannot, so a program stays at the path. The error says that the old copy is not back (it is still at
    /// [`Self::old_copy`]).
    pub fn roll_back(&self) -> io::Result<()> {
        let (path, new, old) = (&self.path, self.new_copy(), self.old_copy());
        match self.kind.swap() {
            Swap::Replace => fs::rename(&old, path),
            Swap::TwoRenames => {
                fs::rename(path, &new)?;
                fs::rename(&old, path).inspect_err(|_| {
                    let _ = fs::rename(&new, path);
                })
            }
        }
    }

    /// Removes the leftovers of updates next to this copy: the files of every process that no longer runs (`runs`
    /// tells, by process id) and those of `replaced`, the process this one replaced (a restart, maybe after an
    /// update), which is quitting. The files of processes that still run are theirs, whichever session or config
    /// folder they belong to. False if one is still there (Windows releases the old program file only shortly after
    /// its process ended). The `.started` marker is not touched: the old process removes it once it has seen it.
    pub fn cleanup(&self, replaced: Option<Pid>, runs: impl Fn(Pid) -> bool) -> bool {
        let (Some(folder), Some(name)) = (self.path.parent(), self.path.file_name().and_then(|n| n.to_str())) else {
            return true;
        };
        let Ok(entries) = fs::read_dir(folder) else { return true };
        let mut clean = true;
        for entry in entries.flatten() {
            let file = entry.file_name();
            let Some(owner) = file.to_str().and_then(|file| UpdateFile::parse(name, file)).and_then(UpdateFile::owner)
            else {
                continue;
            };
            if owner != Pid::current() && (Some(owner) == replaced || !runs(owner)) {
                clean &= remove(&entry.path());
            }
        }
        clean
    }
}

/// Removes the file or folder `path`; true when it is gone (also when it never was there).
pub(super) fn remove(path: &Path) -> bool {
    let removed = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    removed.map_or_else(|e| e.kind() == io::ErrorKind::NotFound, |()| true)
}
