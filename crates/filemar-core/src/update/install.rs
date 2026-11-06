//! Preparing a downloaded package (checksums, taking the program out) and swapping it with the running program.
//! A running program file may be renamed on Windows and Linux but not overwritten on Windows, so the running one
//! becomes `<program>.old` and the new one takes its place; the next start removes the leftovers.

use super::{Package, PackageKind};
use crate::control::Control;
use crate::hash::sha256_file;
use crate::i18n::t;
use crate::tf;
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
) -> Result<(), String> {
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
) -> Result<(), String> {
    let cancelled = || t("The update was cancelled.").to_owned();
    let hash = |path: &Path| sha256_file(path, control, &mut |_| {});
    let got = hash(download).map_err(|e| io_text(&e, control))?;
    if !got.eq_ignore_ascii_case(package.sha256.trim()) {
        return Err(t(
            "The downloaded package is damaged or has been modified (its checksum does not match the release notes).",
        )
        .to_owned());
    }
    let _ = fs::remove_file(new_exe);
    match kind {
        PackageKind::AppImage => fs::rename(download, new_exe).map_err(|e| e.to_string())?,
        PackageKind::Zip => extract_zip(download, &package.exe, new_exe)?,
        PackageKind::Tarball => extract_tarball(download, &package.exe, new_exe)?,
    }
    if control.is_cancelled() {
        return Err(cancelled());
    }
    let got = hash(new_exe).map_err(|e| io_text(&e, control))?;
    if !got.eq_ignore_ascii_case(package.exe_sha256.trim()) {
        return Err(t("The program in the package does not match the checksum in the release notes.").to_owned());
    }
    Ok(())
}

fn io_text(e: &io::Error, control: &Control) -> String {
    if control.is_cancelled() { t("The update was cancelled.").to_owned() } else { e.to_string() }
}

fn missing(exe: &str) -> String {
    tf!("The package does not contain {}.", exe)
}

fn extract_zip(download: &Path, exe: &str, new_exe: &Path) -> Result<(), String> {
    let file = File::open(download).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|e| e.to_string())?;
    let mut entry = match zip.by_name(exe) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Err(missing(exe)),
        Err(e) => return Err(e.to_string()),
    };
    write_new(new_exe, |out| io::copy(&mut entry, out).map(|_| ()))
}

fn extract_tarball(download: &Path, exe: &str, new_exe: &Path) -> Result<(), String> {
    let file = File::open(download).map_err(|e| e.to_string())?;
    let mut gz = flate2::read::GzDecoder::new(BufReader::new(file));
    let mut found = false;
    write_new(new_exe, |out| {
        found = super::tar::extract_one(&mut gz, exe, out)?;
        Ok(())
    })?;
    if found { Ok(()) } else { Err(missing(exe)) }
}

fn write_new(path: &Path, fill: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> Result<(), String> {
    let file = File::create_new(path).map_err(|e| e.to_string())?;
    let mut out = BufWriter::with_capacity(1 << 16, file);
    fill(&mut out).and_then(|()| out.flush()).map_err(|e| e.to_string())?;
    out.into_inner().map_err(|e| e.to_string())?.sync_all().map_err(|e| e.to_string())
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

/// Removes leftovers of an update next to `target` (`.old`, `.new`, `.download`). False if one is still there
/// (Windows releases the old program file only shortly after its process ended).
pub fn cleanup(target: &Path) -> bool {
    let mut clean = true;
    for suffix in [".old", ".new", ".download"] {
        let path = sibling(target, suffix);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => clean = false,
        }
    }
    clean
}
