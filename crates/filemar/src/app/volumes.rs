//! Drives and volumes in the window: mounting a volume from the navigation pane (then showing it), unmounting
//! and ejecting drives from the navigation pane and This PC. The platform does the work on a worker; afterwards
//! the network monitor reads the drives again, every list showing an ejected drive goes to This PC (the workspace's
//! `leave_volume`, asked of every window), and the status bar says what happened. The navigation pane part starts
//! them (its rows' menus and Mount), so its accessor carries the result back.

use super::Root;
use super::nav_pane;
use super::part::{WinCx, WindowRequest};
use super::workspace;
use crate::action_error::Action;
use crate::network::NetworkMonitor;
use crate::tabs::TabId;
use crate::widgets::menu::MenuEntry;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_i18n::tr_mark;
use filemar_platform::{DevicePath, LocationKind};
use filemar_ui_base::notice::Notice;
use gpui::{App, WeakEntity};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub(super) enum VolumeOp {
    /// Mount the device and show it.
    Mount(DevicePath),
    /// Unmount the volume at this folder.
    Unmount(PathBuf),
    /// Unmount and eject / power off the drive at this folder.
    Eject(PathBuf),
}

/// Mounts, unmounts or ejects on a worker; afterwards the window's lists and the status bar follow.
pub(super) fn volume_op(op: VolumeOp, wcx: &mut WinCx<'_, '_>) {
    let platform = filemar_platform::current();
    let job = op.clone();
    let work = move || match &job {
        VolumeOp::Mount(device) => volumes()?.mount(device).map(Some),
        VolumeOp::Unmount(path) => volumes()?.unmount(path).map(|()| None),
        VolumeOp::Eject(path) => platform.places().eject(path).map(|()| None),
    };
    let tab = wcx.read.tabs().strip().active_tab().id();
    filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "volume", work, move |root, result, window, cx| {
        let Some(result) = result else { return };
        root.with_part(nav_pane::at, window, cx, |_, wcx| volume_done(op, tab, result, wcx));
    });
}

/// `tab`: the tab that was active when the operation started.
fn volume_done(op: VolumeOp, tab: TabId, result: std::io::Result<Option<PathBuf>>, wcx: &mut WinCx<'_, '_>) {
    NetworkMonitor::get(wcx.cx).check_now();
    let notice = match (&op, result) {
        (VolumeOp::Mount(_), Ok(Some(folder))) => {
            // The mounted volume is shown in the tab it was mounted from; when another tab is shown by now, it
            // stays where it is (the volume is in the navigation pane).
            if wcx.read.tabs().strip().active_tab().id() == tab {
                let place = filemar_fs::path::Place::Folder(filemar_fs::path::LocalPath::from_system(folder));
                wcx.later(workspace::at, move |w, wcx| w.go(place, wcx));
            }
            return;
        }
        (VolumeOp::Mount(device), Err(e)) => Notice::failure(Action::Mount(device.clone()).failed(e)),
        (VolumeOp::Unmount(path) | VolumeOp::Eject(path), Ok(_)) => {
            let volume = path.clone();
            wcx.later(workspace::at, move |w, wcx| w.leave_volume(&volume, wcx));
            // The other windows show it too. This window is left out: it is being updated already, and a second
            // lease of its root panics.
            let own = wcx.read.id();
            let others: Vec<_> = crate::window_list::Windows::get(wcx.cx)
                .list
                .iter()
                .filter(|w| &w.id != own)
                .filter_map(|w| w.handle.downcast::<Root>())
                .collect();
            for handle in others {
                let volume = path.clone();
                let _ = handle.update(wcx.cx, |root, window, cx| {
                    root.with_part(workspace::at, window, cx, |w, wcx| w.leave_volume(&volume, wcx))
                });
            }
            let name = path.to_string_lossy().into_owned();
            match op {
                VolumeOp::Eject(_) => Notice::info(tf!("drive.can_removed_safely_now", name)),
                _ => Notice::info(tf!("drive.was_unmounted", name)),
            }
        }
        (VolumeOp::Unmount(path) | VolumeOp::Eject(path), Err(e)) => {
            Notice::failure(Action::Remove(path.clone()).failed(e))
        }
        (VolumeOp::Mount(_), Ok(None)) => return,
    };
    wcx.request(WindowRequest::Message(notice));
}

/// "Mount" for a volume that is not mounted (its device; a row of the navigation pane).
pub(super) fn mount_entries(device: &DevicePath, root: &WeakEntity<Root>) -> Vec<MenuEntry> {
    vec![volume_entry(tr_mark!("drive.mount"), VolumeOp::Mount(device.clone()), root)]
}

/// "Eject" and "Unmount" for the drive at `path` (navigation pane, This PC), as far as they apply.
pub(super) fn volume_entries(path: &Path, root: &WeakEntity<Root>, cx: &App) -> Vec<MenuEntry> {
    let snapshot = NetworkMonitor::get(cx).snapshot();
    let mut entries = Vec::new();
    let Some(loc) = snapshot.drives.iter().find(|l| *l.path == *path) else { return entries };
    if matches!(loc.kind, LocationKind::RemovableDrive | LocationKind::OpticalDrive) {
        entries.push(volume_entry(tr_mark!("drive.eject"), VolumeOp::Eject(path.to_path_buf()), root));
    }
    // The system's root cannot be unmounted; other volumes can (Linux).
    if filemar_platform::current().volumes().is_some() && path != Path::new("/") {
        entries.push(volume_entry(tr_mark!("drive.unmount"), VolumeOp::Unmount(path.to_path_buf()), root));
    }
    entries
}

/// The platform's volume functions; `Unsupported` where the user cannot mount volumes.
fn volumes() -> std::io::Result<&'static dyn filemar_platform::Volumes> {
    filemar_platform::current().volumes().ok_or_else(filemar_platform::unsupported)
}

fn volume_entry(label: &'static str, op: VolumeOp, root: &WeakEntity<Root>) -> MenuEntry {
    let weak = root.clone();
    MenuEntry::item(t(label), move |window, cx| {
        let _ =
            weak.update(cx, |root, cx| root.with_part(nav_pane::at, window, cx, |_, wcx| volume_op(op.clone(), wcx)));
    })
}
