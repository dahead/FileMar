//! Preparing a downloaded package (checksums, taking the program and its companions out) and swapping it with the
//! running program. A running program file may be renamed on Windows and Linux but not overwritten on Windows, so
//! the running one becomes `<program>.old` and the new one takes its place; the next start removes the leftovers.
//! Companion files (the plugin host) and the files of the plugins that come with filemar go the same way,
//! `<file>.new` next to them.

use super::{Package, PackageFile, PackageKind};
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

/// Where companion `file` is installed next to the program `exe`: under its own file name. `None` for a name that
/// is no plain file name or is the program's own.
pub fn companion_path(exe: &Path, file: &PackageFile) -> Option<PathBuf> {
    let name = file.path.trim().rsplit(['/', '\\']).next()?;
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains(':');
    (plain && exe.file_name().is_none_or(|own| own != std::ffi::OsStr::new(name))).then(|| exe.with_file_name(name))
}

/// Where the plugins that come with filemar live for the program `exe`: `<prefix>/lib/filemar/plugins` when the
/// program is in a `bin` folder (Linux installs, AppImage, .deb), else `plugins` next to the program (Windows, an
/// unpacked release). Installers and the self-update put them there, filemar reads them from there.
pub fn bundled_plugins_dir(exe: &Path) -> PathBuf {
    let dir = exe.parent().unwrap_or(Path::new(""));
    match (dir.file_name(), dir.parent()) {
        (Some(name), Some(prefix)) if name == "bin" => prefix.join("lib").join("filemar").join("plugins"),
        _ => dir.join("plugins"),
    }
}

/// Where plugin file `file` (`[<top folder>/]plugins/<id>/<path>` in the package) is installed for the program
/// `exe`: below [`bundled_plugins_dir`]. `None` for any other path.
pub fn plugin_file_path(exe: &Path, file: &PackageFile) -> Option<PathBuf> {
    let parts: Vec<&str> = file.path.trim().split(['/', '\\']).collect();
    let rest = &parts[parts.iter().take(2).position(|p| *p == "plugins")? + 1..];
    let plain = |p: &&str| !p.is_empty() && *p != "." && *p != ".." && !p.contains(':');
    (rest.len() >= 2 && rest.iter().all(plain)).then(|| rest.iter().fold(bundled_plugins_dir(exe), |d, p| d.join(p)))
}

/// The files an update installs besides the program `exe`, each with its place (`None`: the manifest names no valid
/// one): the companions next to the program, then the plugin files.
pub fn install_targets<'a>(exe: &Path, package: &'a Package) -> Vec<(Option<PathBuf>, &'a PackageFile)> {
    let companions = package.companions.iter().map(|f| (companion_path(exe, f), f));
    companions.chain(package.plugin_files.iter().map(|f| (plugin_file_path(exe, f), f))).collect()
}

/// Checks the downloaded package against the manifest and writes the program from it to `new_exe` and its
/// companions to `<companion>.new` (an AppImage is the program: it is moved there). Removes them again on any error.
pub fn prepare(
    download: &Path,
    kind: PackageKind,
    package: &Package,
    new_exe: &Path,
    control: &Control,
) -> Result<(), String> {
    let result = prepare_inner(download, kind, package, new_exe, control)
        .and_then(|()| prepare_companions(download, kind, package, new_exe, control));
    if result.is_err() {
        let _ = fs::remove_file(new_exe);
        for target in companion_targets(kind, package, new_exe) {
            let _ = fs::remove_file(sibling(&target, ".new"));
        }
    }
    result
}

/// Where the companions of `package` are installed (the program is `new_exe` without `.new`).
fn companion_targets(kind: PackageKind, package: &Package, new_exe: &Path) -> Vec<PathBuf> {
    if kind == PackageKind::AppImage {
        return Vec::new();
    }
    install_targets(new_exe, package).into_iter().filter_map(|(target, _)| target).collect()
}

fn prepare_companions(
    download: &Path,
    kind: PackageKind,
    package: &Package,
    new_exe: &Path,
    control: &Control,
) -> Result<(), String> {
    if kind == PackageKind::AppImage {
        return Ok(());
    }
    let mut files = Vec::new();
    for (target, file) in install_targets(new_exe, package) {
        let new = sibling(&target.ok_or_else(|| missing(&file.path))?, ".new");
        let _ = fs::remove_file(&new);
        if let Some(parent) = new.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        files.push((new, file));
    }
    match kind {
        PackageKind::Zip => {
            for (new, file) in &files {
                extract_zip(download, &file.path, new)?;
            }
        }
        _ => extract_tarball_files(download, &files, control)?,
    }
    for (new, file) in &files {
        if control.is_cancelled() {
            return Err(t("The update was cancelled.").to_owned());
        }
        let got = sha256_file(new, control, &mut |_| {}).map_err(|e| io_text(&e, control))?;
        if !got.eq_ignore_ascii_case(file.sha256.trim()) {
            return Err(tf!("{} in the package does not match the checksum in the release notes.", file.path));
        }
    }
    Ok(())
}

/// Takes every file of `files` (its new place, its entry) out of the tarball in one pass.
fn extract_tarball_files(download: &Path, files: &[(PathBuf, &PackageFile)], control: &Control) -> Result<(), String> {
    let file = File::open(download).map_err(|e| e.to_string())?;
    let mut gz = flate2::read::GzDecoder::new(BufReader::new(file));
    let mut pending: Vec<(&str, &Path)> =
        files.iter().map(|(new, f)| (f.path.trim().trim_start_matches("./"), new.as_path())).collect();
    super::tar::for_each_file(&mut gz, &mut |name, size, entry| {
        if let Some(i) = pending.iter().position(|(path, _)| *path == name) {
            let (_, new) = pending.swap_remove(i);
            write_new(new, |out| super::tar::copy_entry(entry, size, out)).map_err(io::Error::other)?;
        }
        Ok(!pending.is_empty() && !control.is_cancelled())
    })
    .map_err(|e| e.to_string())?;
    match pending.first() {
        Some((path, _)) if !control.is_cancelled() => Err(missing(path)),
        _ => Ok(()),
    }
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

/// Puts `new_exe` in the place of `target` and each `<companion>.new` in the place of its companion; the old files
/// become `<file>.old`. The new files next to the program get the permissions of the old program (executable
/// bits); plugin files keep their own. On failure the old files stay in place.
pub fn swap(target: &Path, new_exe: &Path, companions: &[PathBuf]) -> io::Result<()> {
    let permissions = fs::metadata(target).map(|m| m.permissions()).ok();
    let mut done: Vec<(&Path, PathBuf, bool)> = Vec::new();
    let pairs = companions.iter().map(|c| (c.as_path(), sibling(c, ".new"))).chain([(target, new_exe.to_path_buf())]);
    for (file, new) in pairs {
        let permissions = permissions.as_ref().filter(|_| file.parent() == target.parent());
        match swap_one(file, &new, permissions) {
            Ok(had_old) => done.push((file, new, had_old)),
            Err(e) => {
                for (file, new, had_old) in done.iter().rev() {
                    let _ = unswap_one(file, new, *had_old);
                }
                return Err(e);
            }
        }
    }
    Ok(())
}

/// One file of [`swap`]; returns whether there was an old file (a new companion has none).
fn swap_one(file: &Path, new: &Path, permissions: Option<&fs::Permissions>) -> io::Result<bool> {
    if !new.exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} is missing", new.display())));
    }
    if let Some(permissions) = permissions {
        fs::set_permissions(new, permissions.clone())?;
    }
    let old = sibling(file, ".old");
    let _ = fs::remove_file(&old);
    let had_old = match fs::rename(file, &old) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    if let Err(e) = fs::rename(new, file) {
        if had_old {
            let _ = fs::rename(&old, file);
        }
        return Err(e);
    }
    Ok(had_old)
}

fn unswap_one(file: &Path, new: &Path, had_old: bool) -> io::Result<()> {
    fs::rename(file, new)?;
    if had_old { fs::rename(sibling(file, ".old"), file) } else { Ok(()) }
}

/// Undoes [`swap`] (the new program could not be started): the new files go back to `new_exe` and
/// `<companion>.new`.
pub fn rollback(target: &Path, new_exe: &Path, companions: &[PathBuf]) -> io::Result<()> {
    unswap_one(target, new_exe, true)?;
    for companion in companions {
        let had_old = sibling(companion, ".old").exists();
        unswap_one(companion, &sibling(companion, ".new"), had_old)?;
    }
    Ok(())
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

/// Removes leftovers of an update below `dir` (`.old` and `.new` files, up to three folders deep: the plugins that
/// come with filemar). False if one is still there.
pub fn cleanup_tree(dir: &Path) -> bool {
    fn walk(dir: &Path, depth: u32, clean: &mut bool) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && depth > 0 => walk(&entry.path(), depth - 1, clean),
                Ok(kind) if kind.is_file() => {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    let leftover = name.ends_with(".old") || name.ends_with(".new");
                    if leftover && fs::remove_file(entry.path()).is_err() {
                        *clean = false;
                    }
                }
                _ => {}
            }
        }
    }
    let mut clean = true;
    walk(dir, 3, &mut clean);
    clean
}
