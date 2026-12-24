//! Preparing a downloaded package (checksums, taking the new copy of filemar out), the files an update puts next to
//! the running copy, and how a new program confirms that it runs. Starting processes is the app's job.

use super::UpdateError;
use super::installation::remove;
use super::release::{Package, PackageContent};
use super::tar::TarError;
use filemar_fs::control::Control;
use filemar_fs::ids::Pid;
use filemar_fs::usage::sha256_file;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

/// The files an update puts next to the program (on macOS next to `filemar.app`), named `<program><suffix>` so that the final rename stays on one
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
    /// The new program (on macOS the app, a folder) process `pid` takes out of its download (`.new-<pid>`).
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
    pub(super) fn owner(self) -> Option<Pid> {
        match self {
            UpdateFile::Old(pid) | UpdateFile::Download(pid) | UpdateFile::New(pid) => Some(pid),
            UpdateFile::Started => None,
        }
    }
}

/// Checks the downloaded package against the manifest and writes the copy of filemar from it to `new`: the program
/// file (an AppImage is the program: it is moved there), or the folder of the macOS app. Removes `new` again on any
/// error.
pub fn prepare(download: &Path, package: &Package, new: &Path, control: &Control) -> Result<(), UpdateError> {
    let result = prepare_inner(download, package, new, control);
    if result.is_err() {
        remove(new);
    }
    result
}

fn prepare_inner(download: &Path, package: &Package, new: &Path, control: &Control) -> Result<(), UpdateError> {
    // An error after a cancel is the cancel.
    let io = |e: io::Error| if control.is_cancelled() { UpdateError::Cancelled } else { UpdateError::from(e) };
    let hash = |path: &Path| sha256_file(path, control, &mut |_| {});
    let got = hash(download).map_err(io)?;
    if got != package.sha256 {
        return Err(UpdateError::PackageDamaged);
    }
    remove(new);
    match &package.content {
        PackageContent::AppImage => fs::rename(download, new).map_err(UpdateError::Io)?,
        PackageContent::Zip { exe } => extract_zip(download, exe, new)?,
        PackageContent::Tarball { exe } => extract_tarball(download, exe, new)?,
        PackageContent::AppBundle { folder } => extract_app(download, folder, new)?,
    }
    if control.is_cancelled() {
        return Err(UpdateError::Cancelled);
    }
    let got = hash(&package.content.kind().program_in(new)).map_err(io)?;
    if got != package.exe_sha256 {
        return Err(UpdateError::ProgramMismatch);
    }
    Ok(())
}

/// Takes the whole app `folder` out of its ZIP, which holds nothing else, with the executable bits.
fn extract_app(download: &Path, folder: &str, new: &Path) -> Result<(), UpdateError> {
    let file = File::open(download).map_err(UpdateError::Io)?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(UpdateError::Archive)?;
    let everything = |_: &Path| true;
    if zip.root_dir(everything).map_err(UpdateError::Archive)?.as_deref() != Some(Path::new(folder)) {
        return Err(UpdateError::Missing(folder.to_owned()));
    }
    zip.extract_unwrapped_root_dir(new, everything).map_err(UpdateError::Archive)?;
    sync_folder(new).map_err(UpdateError::Io)
}

/// Has every file below `folder` written to the disk: after a power failure the installed app is whole.
fn sync_folder(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            sync_folder(&entry.path())?;
        } else if kind.is_file() {
            File::open(entry.path())?.sync_all()?;
        }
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
