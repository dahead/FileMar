//! Preparing a downloaded package (checksums, taking the program out) and swapping it with the running program.
//! A running program file may be renamed on Windows and Linux but not overwritten on Windows, so the running one
//! becomes `<program>.old` and the new one takes its place; the next start removes the leftovers.

use super::UpdateError;
use super::release::{Package, PackageKind};
use super::tar::TarError;
use filemar_fs::control::Control;
use filemar_fs::ids::Pid;
use filemar_fs::usage::{Digest, HashAlgorithm, sha256_file};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

/// `<target><suffix>` next to `target` (`filemar.exe.new`).
pub fn sibling(target: &Path, suffix: &str) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    target.with_file_name(name)
}

/// Checks the downloaded package against the manifest and writes the program from it to `new_exe`
/// (an AppImage is the program: it is moved there). Removes `new_exe` again on any error.
pub fn prepare(
    download: &Path,
    kind: PackageKind,
    package: &Package,
    new_exe: &Path,
    control: &Control,
) -> Result<(), UpdateError> {
    let result = prepare_inner(download, kind, package, new_exe, control);
    if result.is_err() {
        let _ = fs::remove_file(new_exe);
    }
    result
}

fn prepare_inner(
    download: &Path,
    kind: PackageKind,
    package: &Package,
    new_exe: &Path,
    control: &Control,
) -> Result<(), UpdateError> {
    // An error after a cancel is the cancel.
    let io = |e: io::Error| if control.is_cancelled() { UpdateError::Cancelled } else { UpdateError::from(e) };
    let hash = |path: &Path| sha256_file(path, control, &mut |_| {});
    let got = hash(download).map_err(io)?;
    if Digest::from_hex(HashAlgorithm::Sha256, &package.sha256) != Some(got) {
        return Err(UpdateError::PackageDamaged);
    }
    let _ = fs::remove_file(new_exe);
    match kind {
        PackageKind::AppImage => fs::rename(download, new_exe).map_err(UpdateError::Io)?,
        PackageKind::Zip => extract_zip(download, &package.exe, new_exe)?,
        PackageKind::Tarball => extract_tarball(download, &package.exe, new_exe)?,
    }
    if control.is_cancelled() {
        return Err(UpdateError::Cancelled);
    }
    let got = hash(new_exe).map_err(io)?;
    if Digest::from_hex(HashAlgorithm::Sha256, &package.exe_sha256) != Some(got) {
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

/// Puts `new_exe` in the place of `target`; the old program becomes `<target>.old`. The new file gets the
/// permissions of the old one (executable bits). On failure the old program stays in place.
pub fn swap(target: &Path, new_exe: &Path) -> io::Result<()> {
    let old = sibling(target, ".old");
    let _ = fs::remove_file(&old);
    if let Ok(meta) = fs::metadata(target) {
        fs::set_permissions(new_exe, meta.permissions())?;
    }
    fs::rename(target, &old)?;
    if let Err(e) = fs::rename(new_exe, target) {
        let _ = fs::rename(&old, target);
        return Err(e);
    }
    Ok(())
}

/// Undoes [`swap`] (the new program could not be started): the new one goes back to `new_exe`.
pub fn rollback(target: &Path, new_exe: &Path) -> io::Result<()> {
    fs::rename(target, new_exe)?;
    fs::rename(sibling(target, ".old"), target)
}

/// Environment variable that tells a program started after an update where to confirm that it runs.
pub const START_MARKER_ENV: &str = "FILEMAR_UPDATE_STARTED";

/// The file a new program creates when it runs ([`confirm_start`]); the old one quits only once it is there.
pub fn started_marker(target: &Path) -> PathBuf {
    sibling(target, ".started")
}

/// Run first in `main`: a program started after an update confirms that it runs (it loaded and got as far as
/// `main`), so the old one quits instead of rolling the update back. The variable is removed, so programs started
/// from this one (shells in the terminal) do not inherit it.
pub fn confirm_start() {
    let Some(marker) = std::env::var_os(START_MARKER_ENV) else { return };
    // SAFETY: the first thing `main` does, before any other thread exists.
    unsafe { std::env::remove_var(START_MARKER_ENV) };
    let _ = File::create(marker);
}

/// The file process `pid` downloads an update into, next to `target` (`<target>.download-<pid>`, so the final rename
/// stays on one file system). Per process: filemar processes started from one program never share one.
pub fn download_file(target: &Path, pid: Pid) -> PathBuf {
    sibling(target, &format!("{DOWNLOAD}{pid}"))
}

/// The new program process `pid` takes out of a downloaded update (`<target>.new-<pid>`); per process like
/// [`download_file`].
pub fn new_program(target: &Path, pid: Pid) -> PathBuf {
    sibling(target, &format!("{NEW}{pid}"))
}

const DOWNLOAD: &str = ".download-";
const NEW: &str = ".new-";

/// Which leftovers of an update a starting process removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leftovers {
    /// No other filemar process runs: `.old` and the downloads and new programs of every process.
    All,
    /// Others run and this process replaced process `pid` (a restart, maybe for an update): `.old` and that
    /// process's files. The files of the others are theirs.
    Of(Pid),
}

/// Removes leftovers of an update next to `target`. False if one is still there (Windows releases the old program
/// file only shortly after its process ended). The `.started` marker is not touched: the old process removes it
/// once it has seen it.
pub fn cleanup(target: &Path, which: Leftovers) -> bool {
    let mut clean = remove(&sibling(target, ".old"));
    match which {
        Leftovers::Of(pid) => {
            clean &= remove(&download_file(target, pid));
            clean &= remove(&new_program(target, pid));
        }
        Leftovers::All => {
            let (Some(folder), Some(name)) = (target.parent(), target.file_name().and_then(|n| n.to_str())) else {
                return clean;
            };
            let Ok(entries) = fs::read_dir(folder) else { return clean };
            for entry in entries.flatten() {
                let file = entry.file_name();
                let Some(rest) = file.to_str().and_then(|f| f.strip_prefix(name)) else { continue };
                let pid = rest.strip_prefix(DOWNLOAD).or_else(|| rest.strip_prefix(NEW));
                if pid.is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())) {
                    clean &= remove(&entry.path());
                }
            }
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
