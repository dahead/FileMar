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
use filemar_fs::path::LocalPath;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_i18n::tr_mark;
use filemar_platform::DevicePath;
use filemar_ui_base::notice::Notice;
use gpui::{App, WeakEntity};
use gpui_popup_menu::{MenuEntry, MenuItem};
use std::path::Path;

#[derive(Clone, Debug)]
pub(super) enum VolumeOp {
    /// Mount the device and show it.
    Mount(DevicePath),
    /// Take the volume at this folder away.
    Remove(Removal, LocalPath),
}

/// How a mounted volume is taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Removal {
    Unmount,
    /// Unmount and eject or power off the drive.
    Eject,
}

/// What became of a [`VolumeOp`].
enum VolumeDone {
    /// The device's volume, mounted at a folder.
    Mounted(DevicePath, std::io::Result<LocalPath>),
    Removed(Removal, LocalPath, std::io::Result<()>),
}

/// Mounts, unmounts or ejects on a worker; afterwards the window's lists and the status bar follow.
pub(super) fn volume_op(op: VolumeOp, wcx: &mut WinCx<'_, '_>) {
    let platform = filemar_platform::current();
    let work = move || match op {
        VolumeOp::Mount(device) => {
            let mounted = volumes().and_then(|volumes| volumes.mount(&device));
            VolumeDone::Mounted(device, mounted)
        }
        VolumeOp::Remove(removal, volume) => {
            let removed = match removal {
                Removal::Unmount => volumes().and_then(|volumes| volumes.unmount(&volume)),
                Removal::Eject => platform.places().eject(&volume),
            };
            VolumeDone::Removed(removal, volume, removed)
        }
    };
    let tab = wcx.read.tabs().strip().active_tab().id();
    filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "volume", work, move |root, done, window, cx| {
        let Some(done) = done else { return };
        root.with_part(nav_pane::at, window, cx, |_, wcx| volume_done(done, tab, wcx));
    });
}

/// `tab`: the tab that was active when the operation started.
fn volume_done(done: VolumeDone, tab: TabId, wcx: &mut WinCx<'_, '_>) {
    NetworkMonitor::get(wcx.cx).check_now();
    let notice = match done {
        VolumeDone::Mounted(_, Ok(folder)) => {
            // The mounted volume is shown in the tab it was mounted from; when another tab is shown by now, it
            // stays where it is (the volume is in the navigation pane).
            if wcx.read.tabs().strip().active_tab().id() == tab {
                let place = filemar_fs::path::Place::Folder(folder);
                wcx.later(workspace::at, move |w, wcx| w.go(place, wcx));
            }
            return;
        }
        VolumeDone::Mounted(device, Err(e)) => Notice::failure(Action::Mount(device).failed(e)),
        VolumeDone::Removed(removal, path, Ok(())) => {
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
            match removal {
                Removal::Eject => Notice::info(tf!("drive.can_removed_safely_now", name)),
                Removal::Unmount => Notice::info(tf!("drive.was_unmounted", name)),
            }
        }
        VolumeDone::Removed(_, path, Err(e)) => Notice::failure(Action::Remove(path).failed(e)),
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
    let remove = |removal| VolumeOp::Remove(removal, loc.path.clone());
    if loc.kind.ejectable() {
        entries.push(volume_entry(tr_mark!("drive.eject"), remove(Removal::Eject), root));
    }
    if filemar_platform::current().volumes().is_some_and(|volumes| volumes.can_unmount(&loc.path)) {
        entries.push(volume_entry(tr_mark!("drive.unmount"), remove(Removal::Unmount), root));
    }
    entries
}

/// The platform's volume functions; `Unsupported` where the user cannot mount volumes.
fn volumes() -> std::io::Result<&'static dyn filemar_platform::Volumes> {
    filemar_platform::current().volumes().ok_or_else(filemar_platform::unsupported)
}

fn volume_entry(label: &'static str, op: VolumeOp, root: &WeakEntity<Root>) -> MenuEntry {
    let weak = root.clone();
    MenuItem::new(t(label), move |window, cx| {
        let _ =
            weak.update(cx, |root, cx| root.with_part(nav_pane::at, window, cx, |_, wcx| volume_op(op.clone(), wcx)));
    })
    .into()
}
