//! Sidebar locations: known user folders and OneDrive / synced SharePoint and Teams libraries (read from the
//! OneDrive configuration in the registry). Drives are in the `drives` module.

use super::registry::Key;
use super::util::{KernelPath, ShellPath, WideString, from_wide_string};
use crate::LocationName;
use crate::common::cloud_sources::CloudSource;
use crate::types::{CloudEntry, CloudId, CloudProvider, Location, LocationGroup, LocationKind};
use filemar_fs::path::{DriveLetter, LocalPath, PathCase, PathKey, UncPath};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, GetDriveTypeW};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile,
    FOLDERID_Videos, KF_FLAG_DEFAULT, SHFILEINFOW, SHGFI_DISPLAYNAME, SHGetFileInfoW, SHGetKnownFolderPath,
    SHLoadIndirectString,
};
use windows::core::GUID;

/// `GetDriveTypeW`: a network drive.
const DRIVE_REMOTE: u32 = 4;

fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: `id` is a valid GUID; the string the call returns is freed below.
    let ptr = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: a successful call returns a NUL-terminated string.
    let path = unsafe { ptr.to_string() }.ok();
    // SAFETY: the string was allocated by `SHGetKnownFolderPath` and is not used after this.
    unsafe { CoTaskMemFree(Some(ptr.0.cast())) };
    path.map(PathBuf::from)
}

/// The name Explorer shows for a local folder (localized for known folders, e.g. "Dokumente").
fn display_name(path: &Path) -> Option<String> {
    let wide = ShellPath::new(path).ok()?;
    let mut info = SHFILEINFOW::default();
    let size = size_of::<SHFILEINFOW>() as u32;
    // SAFETY: `wide` is a `ShellPath`, and `info` has the announced size.
    let ok = unsafe {
        SHGetFileInfoW(wide.as_pcwstr(), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size, SHGFI_DISPLAYNAME)
    };
    Some(from_wide_string(&info.szDisplayName)).filter(|n| ok != 0 && !n.is_empty())
}

/// A folder on another computer (a UNC path or a mapped network drive): looking at it may wait for an
/// unreachable server for a long time. Asking for the drive type does not contact the server.
fn on_network(path: &Path) -> bool {
    if UncPath::of(path).is_some() {
        return true;
    }
    let Some(drive) = DriveLetter::of(path) else { return false };
    let Ok(root) = KernelPath::new(drive.root().as_path()) else { return false };
    // SAFETY: plain call with a `KernelPath`.
    unsafe { GetDriveTypeW(root.as_pcwstr()) == DRIVE_REMOTE }
}

/// The localized name of a known folder from its description ("Dokumente"), without touching the folder.
fn localized_name(id: &GUID) -> Option<String> {
    let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FolderDescriptions\{{{id:?}}}");
    let source = WideString::new(Key::open_machine(&key).ok()?.string("LocalizedName")?).ok()?;
    let mut buf = [0u16; 260];
    // SAFETY: `source` is a `WideString`; the buffer is written within its length.
    unsafe { SHLoadIndirectString(source.as_pcwstr(), &mut buf, None) }.ok()?;
    Some(from_wide_string(&buf)).filter(|n| !n.is_empty())
}

pub(crate) fn user_folders() -> Vec<Location> {
    let folders: [(&GUID, LocationKind); 7] = [
        (&FOLDERID_Desktop, LocationKind::Desktop),
        (&FOLDERID_Downloads, LocationKind::Downloads),
        (&FOLDERID_Documents, LocationKind::Documents),
        (&FOLDERID_Pictures, LocationKind::Pictures),
        (&FOLDERID_Music, LocationKind::Music),
        (&FOLDERID_Videos, LocationKind::Videos),
        (&FOLDERID_Profile, LocationKind::Home),
    ];
    folders
        .into_iter()
        .filter_map(|(id, kind)| {
            let path = known_folder(id)?;
            // A folder redirected to a server is listed without a look at it (an unreachable server held up the
            // whole first read of the locations); opening it tells whether it is there.
            let name = if on_network(&path) {
                localized_name(id)
            } else if path.is_dir() {
                display_name(&path)
            } else {
                return None;
            };
            // Without the system's name: the profile by its folder's name, the others by their kind.
            let name = match (name, kind) {
                (Some(name), _) => LocationName::Given(name),
                (None, LocationKind::Home) => LocationName::Given(file_name(&path)),
                (None, _) => LocationName::OfKind,
            };
            Some(Location::new(name, LocalPath::from_system(path), LocationGroup::User, kind))
        })
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The id of OneDrive account `account`.
fn onedrive(account: &str) -> CloudId {
    CloudId::Account { provider: CloudProvider::OneDrive, account: Some(account.to_owned()) }
}

/// A OneDrive folder: the Cloud Files API keeps its sync state (Status column).
fn cloud(name: LocationName, path: &Path, indent: u8, id: &CloudId) -> Location {
    let entry = CloudEntry { id: id.clone(), account: None };
    Location { indent, sync_state: true, ..Location::cloud(name, LocalPath::from_system(path), entry) }
}

/// OneDrive (personal and business) and synced SharePoint/Teams libraries, grouped by organization folder.
pub(crate) struct OneDrive;

impl CloudSource for OneDrive {
    fn folders(&self) -> Vec<Location> {
        onedrive_folders()
    }

    /// A library's folder is registered as a sync root too.
    fn owns_subfolders(&self) -> bool {
        true
    }
}

fn onedrive_folders() -> Vec<Location> {
    let case = PathCase::Insensitive;
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut libraries: Vec<(PathBuf, CloudId)> = Vec::new();
    if let Ok(accounts) = Key::open_user(r"Software\Microsoft\OneDrive\Accounts") {
        for account_name in accounts.subkeys() {
            let Ok(account) = accounts.open_sub(&account_name) else { continue };
            let id = onedrive(&account_name);
            let user_folder = account.string("UserFolder").map(PathBuf::from).filter(|p| p.is_dir());
            if let Some(folder) = &user_folder
                && seen.insert(case.path_key(folder))
            {
                let name = if account_name.eq_ignore_ascii_case("Personal") {
                    LocationName::OneDrivePersonal
                } else {
                    LocationName::Given(file_name(folder))
                };
                result.push(cloud(name, folder, 0, &id));
            }
            let Ok(tenants) = account.open_sub("Tenants") else { continue };
            for tenant_name in tenants.subkeys() {
                let Ok(tenant) = tenants.open_sub(&tenant_name) else { continue };
                // The value names are the local paths of the synced libraries.
                for folder in tenant.value_names() {
                    let folder = filemar_fs::path::trim_trailing_separator(Path::new(&folder));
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
            let id = onedrive(var);
            result.push(cloud(LocationName::from("OneDrive"), &path, 0, &id));
        }
    }
    result
}

/// Libraries in the same organization folder ("C:\Users\x\Contoso Ltd\Team - Documents") are listed below that
/// folder, together with libraries that exist only on disk.
fn group_libraries(libraries: &[(PathBuf, CloudId)], seen: &mut HashSet<PathKey>, result: &mut Vec<Location>) {
    let case = PathCase::Insensitive;
    let mut groups: BTreeMap<PathKey, (PathBuf, &CloudId, Vec<&PathBuf>)> = BTreeMap::new();
    for (lib, id) in libraries {
        let parent = lib.parent().map_or_else(|| lib.clone(), Path::to_path_buf);
        groups.entry(case.path_key(&parent)).or_insert_with(|| (parent, id, Vec::new())).2.push(lib);
    }
    for (parent_key, (parent, id, libs)) in groups {
        let parent_is_container = !libs.iter().any(|l| case.path_key(l) == parent_key);
        if parent_is_container && seen.insert(parent_key) {
            result.push(cloud(LocationName::Given(file_name(&parent)), &parent, 0, id));
            let mut all: BTreeMap<PathKey, PathBuf> = libs.iter().map(|l| (case.path_key(l), (*l).clone())).collect();
            if let Ok(entries) = std::fs::read_dir(&parent) {
                for entry in entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
                    all.entry(case.path_key(&entry.path())).or_insert_with(|| entry.path());
                }
            }
            for (key, lib) in all {
                if seen.insert(key) {
                    result.push(cloud(LocationName::Given(file_name(&lib)), &lib, 1, id));
                }
            }
        } else {
            for lib in libs {
                if seen.insert(case.path_key(lib)) {
                    result.push(cloud(LocationName::Given(file_name(lib)), lib, 0, id));
                }
            }
        }
    }
}
