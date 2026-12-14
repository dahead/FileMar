//! Preparing a downloaded package (checksums, taking the program out) and swapping it with the running program.
//! The running one becomes `<program>.old-<pid>` and the new one takes its place ([`ProgramSwap`]: on Linux in one
//! rename, so there is a program at the path at every moment; on Windows a running program may be renamed but not
//! replaced). Starting processes remove the leftovers of processes that no longer run ([`cleanup`]).

use super::UpdateError;
use super::release::{Package, PackageContent};
use super::tar::TarError;
use filemar_fs::control::Control;
use filemar_fs::ids::Pid;
use filemar_fs::usage::sha256_file;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

/// The files an update puts next to the program, named `<program><suffix>` so that the final rename stays on one
/// file system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateFile {
    /// The program process `pid` replaced (`.old-<pid>`), removed by the next start once that process ended.
    Old(Pid),
    /// Created by a new program when it runs ([`confirm_start`]); the old one quits only once it is there.
    Started,
    /// The package process `pid` downloads (`.download-<pid>`). Per process: filemar processes started from one
    /// program never share one.
    Download(Pid),
    /// The new program process `pid` takes out of its download (`.new-<pid>`).
    New(Pid),
}

const OLD: &str = ".old-";
const STARTED: &str = ".started";
const DOWNLOAD: &str = ".download-";
const NEW: &str = ".new-";

impl UpdateFile {
    /// This file next to `program`.
    pub fn next_to(self, program: &Path) -> PathBuf {
        let suffix = match self {
            UpdateFile::Old(pid) => format!("{OLD}{pid}"),
            UpdateFile::Started => STARTED.to_owned(),
            UpdateFile::Download(pid) => format!("{DOWNLOAD}{pid}"),
            UpdateFile::New(pid) => format!("{NEW}{pid}"),
        };
        let mut name = program.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        program.with_file_name(name)
    }

    /// The update file `name` is, next to a program named `program`; `None` for any other file.
    pub fn parse(program: &str, name: &str) -> Option<UpdateFile> {
        let suffix = name.strip_prefix(program)?;
        let pid = |rest: &str| rest.bytes().all(|b| b.is_ascii_digit()).then(|| rest.parse().ok()).flatten();
        if suffix == STARTED {
            Some(UpdateFile::Started)
        } else if let Some(rest) = suffix.strip_prefix(OLD) {
            pid(rest).map(UpdateFile::Old)
        } else if let Some(rest) = suffix.strip_prefix(DOWNLOAD) {
            pid(rest).map(UpdateFile::Download)
        } else {
            pid(suffix.strip_prefix(NEW)?).map(UpdateFile::New)
        }
    }

    /// The process the file belongs to; `None` for the `.started` marker, which is no one's leftover.
    fn owner(self) -> Option<Pid> {
        match self {
            UpdateFile::Old(pid) | UpdateFile::Download(pid) | UpdateFile::New(pid) => Some(pid),
            UpdateFile::Started => None,
        }
    }
}

/// How the new program takes the place of the running one (the platform's installation says which).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramSwap {
    /// The running program gets a second name (`.old-<pid>`, a hard link), then the new one is renamed over it: one
    /// rename, so there is a program at the path at every moment (Linux). Where no hard link can be made, as
    /// [`ProgramSwap::TwoRenames`].
    Replace,
    /// The running program is renamed to `.old-<pid>`, then the new one to its path; in between there is none
    /// (Windows: a running program may be renamed, not replaced).
    TwoRenames,
}

/// Checks the downloaded package against the manifest and writes the program from it to `new_exe`
/// (an AppImage is the program: it is moved there). Removes `new_exe` again on any error.
pub fn prepare(download: &Path, package: &Package, new_exe: &Path, control: &Control) -> Result<(), UpdateError> {
    let result = prepare_inner(download, package, new_exe, control);
    if result.is_err() {
        let _ = fs::remove_file(new_exe);
    }
    result
}

fn prepare_inner(download: &Path, package: &Package, new_exe: &Path, control: &Control) -> Result<(), UpdateError> {
    // An error after a cancel is the cancel.
    let io = |e: io::Error| if control.is_cancelled() { UpdateError::Cancelled } else { UpdateError::from(e) };
    let hash = |path: &Path| sha256_file(path, control, &mut |_| {});
    let got = hash(download).map_err(io)?;
    if got != package.sha256 {
        return Err(UpdateError::PackageDamaged);
    }
    let _ = fs::remove_file(new_exe);
    match &package.content {
        PackageContent::AppImage => fs::rename(download, new_exe).map_err(UpdateError::Io)?,
        PackageContent::Zip { exe } => extract_zip(download, exe, new_exe)?,
        PackageContent::Tarball { exe } => extract_tarball(download, exe, new_exe)?,
    }
    if control.is_cancelled() {
        return Err(UpdateError::Cancelled);
    }
    let got = hash(new_exe).map_err(io)?;
    if got != package.exe_sha256 {
        return Err(UpdateError::ProgramMismatch);
    }
    Ok(())
}

fn extract_zip(download: &Path, exe: &str, new_exe: &Path) -> Result<(), UpdateError> {
    let file = File::open(download).map_err(UpdateError::Io)?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(UpdateError::Archive)?;
    let mut entry = match zip.by_name(exe) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Err(UpdateError::Missing(exe.to_owned())),
        Err(e) => return Err(UpdateError::Archive(e)),
    };
    write_new(new_exe, |out| io::copy(&mut entry, out).map(|_| ()).map_err(UpdateError::Io))
}

fn extract_tarball(download: &Path, exe: &str, new_exe: &Path) -> Result<(), UpdateError> {
    let file = File::open(download).map_err(UpdateError::Io)?;
    let mut gz = flate2::read::GzDecoder::new(BufReader::new(file));
    let mut found = false;
    write_new(new_exe, |out| {
        found = super::tar::extract_one(&mut gz, exe, out).map_err(|e| match e {
            TarError::Io(e) => UpdateError::Io(e),
            e => UpdateError::Tar(e),
        })?;
        Ok(())
    })?;
    if found { Ok(()) } else { Err(UpdateError::Missing(exe.to_owned())) }
}

fn write_new(path: &Path, fill: impl FnOnce(&mut dyn Write) -> Result<(), UpdateError>) -> Result<(), UpdateError> {
    let file = File::create_new(path).map_err(UpdateError::Io)?;
    let mut out = BufWriter::with_capacity(1 << 16, file);
    fill(&mut out)?;
    out.flush().map_err(UpdateError::Io)?;
    out.into_inner().map_err(|e| UpdateError::Io(e.into_error()))?.sync_all().map_err(UpdateError::Io)
}

/// Puts `new_exe` in the place of `target` as `how` says; the old program becomes `<target>.old-<pid>` (this
/// process). The new file gets the permissions of the old one (executable bits). On failure the old program stays
/// in place.
pub fn swap(target: &Path, new_exe: &Path, how: ProgramSwap) -> io::Result<()> {
    let old = UpdateFile::Old(Pid::current()).next_to(target);
    let _ = fs::remove_file(&old);
    if let Ok(meta) = fs::metadata(target) {
        fs::set_permissions(new_exe, meta.permissions())?;
    }
    if how == ProgramSwap::Replace && fs::hard_link(target, &old).is_ok() {
        if let Err(e) = fs::rename(new_exe, target) {
            let _ = fs::remove_file(&old);
            return Err(e);
        }
        return Ok(());
    }
    fs::rename(target, &old)?;
    if let Err(e) = fs::rename(new_exe, target) {
        let _ = fs::rename(&old, target);
        return Err(e);
    }
    Ok(())
}

/// Undoes [`swap`] (the new program could not be started): the old program goes back to `target`. With
/// [`ProgramSwap::Replace`] in one rename over the new one; else the new one goes back to `new_exe` first, and
/// returns to `target` when the old one cannot, so a program stays at the path. The error says that the old program
/// is not back (it is still at `<target>.old-<pid>`).
pub fn rollback(target: &Path, new_exe: &Path, how: ProgramSwap) -> io::Result<()> {
    let old = UpdateFile::Old(Pid::current()).next_to(target);
    match how {
        ProgramSwap::Replace => fs::rename(&old, target),
        ProgramSwap::TwoRenames => {
            fs::rename(target, new_exe)?;
            fs::rename(&old, target).inspect_err(|_| {
                let _ = fs::rename(new_exe, target);
            })
        }
    }
}

/// Environment variable that tells a program started after an update where to confirm that it runs.
pub const START_MARKER_ENV: &str = "FILEMAR_UPDATE_STARTED";

/// Run first in `main`: a program started after an update confirms that it runs (it loaded and got as far as
/// `main`), so the old one quits instead of rolling the update back. The variable is removed, so programs started
/// from this one (shells in the terminal) do not inherit it.
pub fn confirm_start() {
    let Some(marker) = std::env::var_os(START_MARKER_ENV) else { return };
    // SAFETY: the first thing `main` does, before any other thread exists.
    unsafe { std::env::remove_var(START_MARKER_ENV) };
    let _ = File::create(marker);
}

/// Removes the leftovers of updates next to `target`: the files of every process that no longer runs (`runs`
/// tells, by process id) and those of `replaced`, the process this one replaced (a restart, maybe after an update),
/// which is quitting. The files of processes that still run are theirs, whichever session or config folder they
/// belong to. False if one is still there (Windows releases the old program file only shortly after its process
/// ended). The `.started` marker is not touched: the old process removes it once it has seen it.
pub fn cleanup(target: &Path, replaced: Option<Pid>, runs: impl Fn(Pid) -> bool) -> bool {
    let (Some(folder), Some(name)) = (target.parent(), target.file_name().and_then(|n| n.to_str())) else {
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

/// Removes `path`; true when it is gone (also when it never was there).
fn remove(path: &Path) -> bool {
    match fs::remove_file(path) {
        Ok(()) => true,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}
