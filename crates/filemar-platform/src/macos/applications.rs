//! The applications that can open a file or a folder, as the Finder offers them under "Open With" (Launch Services).

use super::{file_url, icons, opener};
use crate::types::{AppInfo, AppStart, AppsFor};
use filemar_core::folder_apps::FolderApp;
use filemar_core::program::{Arg, Piece, Placeholder, Program};
use filemar_fs::listing::Ext;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSBundle, NSURL};
use objc2_uniform_type_identifiers::UTTypeFolder;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The applications that can open `file`, the default one first.
pub(super) fn apps_for(file: AppsFor<'_>) -> Vec<AppInfo> {
    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let (default, all) = match file {
            AppsFor::Local(path) => {
                let Ok(url) = file_url::of(path) else { return Vec::new() };
                (workspace.URLForApplicationToOpenURL(&url), workspace.URLsForApplicationsToOpenURL(&url))
            }
            AppsFor::Named(name) => {
                let ty = icons::content_type(Ext::of_path(Path::new(name)).as_ref());
                (workspace.URLForApplicationToOpenContentType(&ty), workspace.URLsForApplicationsToOpenContentType(&ty))
            }
        };
        let default = default.and_then(|url| url.to_file_path());
        let mut seen = HashSet::new();
        let bundles = default.iter().cloned().chain(paths(&all));
        bundles
            .filter(|bundle| seen.insert(bundle.clone()))
            .map(|bundle| AppInfo {
                name: name(&bundle),
                is_default: default.as_ref() == Some(&bundle),
                start: AppStart::Bundle(bundle),
            })
            .collect()
    })
}

/// The applications that can open a folder (Terminal, editors), by name, without filemar itself.
pub(super) fn for_folders() -> Vec<FolderApp> {
    let bundles: Vec<PathBuf> = autoreleasepool(|_| {
        // SAFETY: a constant of the framework.
        let all = NSWorkspace::sharedWorkspace().URLsForApplicationsToOpenContentType(unsafe { UTTypeFolder });
        let own = NSBundle::mainBundle().bundleIdentifier();
        let is_own =
            |app: &NSURL| own.is_some() && NSBundle::bundleWithURL(app).and_then(|b| b.bundleIdentifier()) == own;
        all.iter().filter(|app| !is_own(app)).filter_map(|app| app.to_file_path()).collect()
    });
    let mut found: Vec<FolderApp> = bundles
        .iter()
        .filter_map(|bundle| {
            let args = [
                Arg::from_iter([Piece::Text(opener::WITH_APPLICATION.to_owned())]),
                Arg::from_iter([Piece::Text(bundle.to_str()?.to_owned())]),
                Placeholder::Path.into(),
            ];
            Some(FolderApp::new(name(bundle), Program::new(opener::OPEN), args.into_iter().collect()))
        })
        .collect();
    found.sort_by_key(|app| app.name.to_lowercase());
    // Several versions of one application.
    found.dedup_by(|a, b| a.name == b.name);
    found
}

fn paths(urls: &Retained<NSArray<NSURL>>) -> impl Iterator<Item = PathBuf> {
    urls.iter().filter_map(|url| url.to_file_path())
}

/// The name of the application at `bundle`: its folder's without the extension.
fn name(bundle: &Path) -> String {
    bundle.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
