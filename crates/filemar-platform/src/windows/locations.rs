//! Sidebar locations: known user folders and OneDrive / synced SharePoint and Teams libraries (read from the
//! OneDrive configuration in the registry). Drives are in `drives.rs`.

use super::registry::Key;
use super::util::{from_wide_string, wide, wide_shell};
use crate::{CloudId, CloudProvider, Location, LocationGroup, LocationKind};
use filemar_core::paths::PathCase;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, GetDriveTypeW};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile,
    FOLDERID_Videos, KF_FLAG_DEFAULT, SHFILEINFOW, SHGFI_DISPLAYNAME, SHGetFileInfoW, SHGetKnownFolderPath,
    SHLoadIndirectString,
};
use windows::core::{GUID, PCWSTR};

/// `GetDriveTypeW`: a network drive.
const DRIVE_REMOTE: u32 = 4;

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let ptr = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    let path = unsafe { ptr.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(ptr.0.cast())) };
    path.map(PathBuf::from)
}

/// The name Explorer shows for a local folder (localized for known folders, e.g. "Dokumente").
fn display_name(path: &Path) -> Option<String> {
    let wide = wide_shell(path);
    let mut info = SHFILEINFOW::default();
    let size = size_of::<SHFILEINFOW>() as u32;
    let ok = unsafe {
        SHGetFileInfoW(PCWSTR(wide.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size, SHGFI_DISPLAYNAME)
    };
    Some(from_wide_string(&info.szDisplayName)).filter(|n| ok != 0 && !n.is_empty())
}

/// A folder on another computer (a UNC path or a mapped network drive): looking at it may wait for an
/// unreachable server for a long time. Asking for the drive type does not contact the server.
fn is_remote(path: &Path) -> bool {
    let text = path.to_string_lossy();
    if text.starts_with(r"\\") {
        return true;
    }
    let Some(drive) = text.get(..2).filter(|d| d.ends_with(':')) else { return false };
    let root = wide(format!("{drive}\\"));
    // SAFETY: plain call with a NUL-terminated root path.
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_REMOTE }
}

/// The localized name of a known folder from its description ("Dokumente"), without touching the folder.
fn localized_name(id: &GUID) -> Option<String> {
    let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FolderDescriptions\{{{id:?}}}");
    let source = wide(Key::open_machine(&key).ok()?.string("LocalizedName")?);
    let mut buf = [0u16; 260];
    // SAFETY: `source` is NUL-terminated; the buffer is written within its length.
    unsafe { SHLoadIndirectString(PCWSTR(source.as_ptr()), &mut buf, None) }.ok()?;
    Some(from_wide_string(&buf)).filter(|n| !n.is_empty())
}

pub fn user_folders() -> Vec<Location> {
    let folders: [(&GUID, &str, LocationKind); 7] = [
        (&FOLDERID_Desktop, "Desktop", LocationKind::Desktop),
        (&FOLDERID_Downloads, "Downloads", LocationKind::Downloads),
        (&FOLDERID_Documents, "Documents", LocationKind::Documents),
        (&FOLDERID_Pictures, "Pictures", LocationKind::Pictures),
        (&FOLDERID_Music, "Music", LocationKind::Music),
        (&FOLDERID_Videos, "Videos", LocationKind::Videos),
        (&FOLDERID_Profile, "", LocationKind::Home),
    ];
    folders
        .into_iter()
        .filter_map(|(id, fallback, kind)| {
            let path = known_folder(id)?;
            // A folder redirected to a server is listed without a look at it (an unreachable server held up the
            // whole first read of the locations); opening it tells whether it is there.
            let name = if is_remote(&path) {
                localized_name(id).unwrap_or_else(|| file_name(&path, fallback))
            } else if path.is_dir() {
                display_name(&path).unwrap_or_else(|| file_name(&path, fallback))
            } else {
                return None;
            };
            Some(Location::new(name, path, LocationGroup::User, kind))
        })
        .collect()
}

fn file_name(path: &Path, fallback: &str) -> String {
    match path.file_name() {
        Some(n) if fallback.is_empty() => n.to_string_lossy().into_owned(),
        _ => fallback.to_owned(),
    }
}

/// A OneDrive folder: the Cloud Files API keeps its sync state (Status column).
fn cloud(name: String, path: &Path, indent: u8, id: &CloudId) -> Location {
    let kind = LocationKind::Cloud(CloudProvider::OneDrive);
    Location {
        indent,
        cloud: Some(id.clone()),
        sync_state: true,
        ..Location::new(name, path, LocationGroup::Cloud, kind)
    }
}

/// OneDrive (personal and business) and synced SharePoint/Teams libraries, grouped by organization folder.
pub fn cloud_folders() -> Vec<Location> {
    let case = PathCase::Insensitive;
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut libraries: Vec<(PathBuf, CloudId)> = Vec::new();
    if let Ok(accounts) = Key::open_user(r"Software\Microsoft\OneDrive\Accounts") {
        for account_name in accounts.subkeys() {
            let Ok(account) = accounts.open_sub(&account_name) else { continue };
            let id = CloudId::new("onedrive", &account_name);
            let user_folder = account.string("UserFolder").map(PathBuf::from).filter(|p| p.is_dir());
            if let Some(folder) = &user_folder
                && seen.insert(case.path_key(folder))
            {
                let name = if account_name.eq_ignore_ascii_case("Personal") {
                    "OneDrive - Personal".to_owned()
                } else {
                    file_name(folder, "")
                };
                result.push(cloud(name, folder, 0, &id));
            }
            let Ok(tenants) = account.open_sub("Tenants") else { continue };
            for tenant_name in tenants.subkeys() {
                let Ok(tenant) = tenants.open_sub(&tenant_name) else { continue };
                // The value names are the local paths of the synced libraries.
                for folder in tenant.value_names() {
                    let folder = filemar_core::paths::trim_trailing_separator(Path::new(&folder));
                    let inside_user = user_folder.as_ref().is_some_and(|u| case.is_under(&folder, u));
                    if folder.as_os_str().len() >= 3 && !inside_user && folder.is_dir() {
                        libraries.push((folder, id.clone()));
                    }
                }
            }
        }
    }
    group_libraries(&libraries, &mut seen, &mut result);
    for var in ["OneDriveCommercial", "OneDriveConsumer", "OneDrive"] {
        if let Some(path) = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_dir())
            && seen.insert(case.path_key(&path))
        {
            let id = CloudId::new("onedrive", var);
            result.push(cloud(file_name(&path, "OneDrive"), &path, 0, &id));
        }
    }
    result
}

/// Libraries in the same organization folder ("C:\Users\x\Contoso Ltd\Team - Documents") are listed below that
/// folder, together with libraries that exist only on disk.
fn group_libraries(libraries: &[(PathBuf, CloudId)], seen: &mut HashSet<String>, result: &mut Vec<Location>) {
    let case = PathCase::Insensitive;
    let mut groups: BTreeMap<String, (PathBuf, Vec<&PathBuf>)> = BTreeMap::new();
    let id_of = |lib: &Path| libraries.iter().find(|(l, _)| l == lib).map(|(_, id)| id.clone());
    for (lib, _) in libraries {
        let parent = lib.parent().map_or_else(|| lib.clone(), Path::to_path_buf);
        groups.entry(case.path_key(&parent)).or_insert_with(|| (parent, Vec::new())).1.push(lib);
    }
    for (parent_key, (parent, libs)) in groups {
        let parent_is_container = !libs.iter().any(|l| case.path_key(l) == parent_key);
        let id = id_of(libs[0]).unwrap_or_else(|| CloudId::new("onedrive", ""));
        if parent_is_container && seen.insert(parent_key) {
            result.push(cloud(file_name(&parent, ""), &parent, 0, &id));
            let mut all: BTreeMap<String, PathBuf> = libs.iter().map(|l| (case.path_key(l), (*l).clone())).collect();
            if let Ok(entries) = std::fs::read_dir(&parent) {
                for entry in entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
                    all.entry(case.path_key(&entry.path())).or_insert_with(|| entry.path());
                }
            }
            for (key, lib) in all {
                if seen.insert(key) {
                    result.push(cloud(file_name(&lib, ""), &lib, 1, &id));
                }
            }
        } else {
            for lib in libs {
                if seen.insert(case.path_key(lib)) {
                    result.push(cloud(file_name(lib, ""), lib, 0, &id));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_folders_exist() {
        let folders = user_folders();
        assert!(folders.iter().any(|l| l.kind == LocationKind::Home));
        assert!(folders.iter().all(|l| l.path.is_dir() && !l.name.is_empty()));
    }

    /// A Documents folder redirected to an unreachable server held up the first read of all locations (`is_dir`
    /// and `SHGetFileInfo` waited for the server); such folders are now listed without being touched.
    #[test]
    fn remote_folders_are_recognized_without_touching_them() {
        assert!(is_remote(Path::new(r"\\no-such-server-filemar\home\Documents")));
        let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        assert!(!is_remote(Path::new(&format!(r"{system}\Users"))));
        assert!(!is_remote(Path::new("relative")));
        let name = localized_name(&FOLDERID_Documents).expect("the description of Documents");
        assert!(!name.is_empty() && !name.starts_with('@'), "{name}");
    }

    #[test]
    fn libraries_grouped_by_organization() {
        let dir = tempfile::tempdir().unwrap();
        let org = dir.path().join("Contoso Ltd");
        for lib in ["Team - Documents", "Sales - Files", "Local only"] {
            std::fs::create_dir_all(org.join(lib)).unwrap();
        }
        let single = dir.path().join("Other Org").join("Single");
        std::fs::create_dir_all(&single).unwrap();
        let id = CloudId::new("onedrive", "Business1");
        let libs: Vec<(PathBuf, CloudId)> =
            [org.join("Team - Documents"), org.join("Sales - Files"), single.clone()].map(|l| (l, id.clone())).into();
        let mut result = Vec::new();
        group_libraries(&libs, &mut HashSet::new(), &mut result);
        let names: Vec<(&str, u8)> = result.iter().map(|l| (l.name.as_str(), l.indent)).collect();
        assert!(names.contains(&("Contoso Ltd", 0)));
        assert!(names.contains(&("Local only", 1)));
        assert!(names.contains(&("Team - Documents", 1)));
        assert!(names.contains(&("Other Org", 0)) && names.contains(&("Single", 1)));
        assert_eq!(result.len(), 6, "{names:?}");
        let _ = cloud_folders(); // must not fail without OneDrive
    }
}
