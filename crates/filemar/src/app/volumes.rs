//! Drives and volumes in the window: mounting a volume from the navigation pane (then showing it), unmounting
//! and ejecting drives from the navigation pane and This PC. The platform does the work on a worker; afterwards
//! the network monitor reads the drives again, every list showing an ejected drive goes to This PC, and the status
//! bar says what happened.

use super::Root;
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_i18n::tr_mark;
use filemar_platform::LocationKind;
use gpui::{App, Context, WeakEntity};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub(super) enum VolumeOp {
    /// Mount the device and show it.
    Mount(String),
    /// Unmount the volume at this folder.
    Unmount(PathBuf),
    /// Unmount and eject / power off the drive at this folder.
    Eject(PathBuf),
}

impl Root {
    pub(super) fn volume_op(&mut self, op: VolumeOp, cx: &mut Context<Self>) {
        let platform = filemar_platform::current();
        let job = op.clone();
        let work = move || match &job {
            VolumeOp::Mount(device) => volumes()?.mount(device).map(Some),
            VolumeOp::Unmount(path) => volumes()?.unmount(path).map(|()| None),
            VolumeOp::Eject(path) => platform.places().eject(path).map(|()| None),
        };
        let tab = self.tabs.strip().active_tab().id();
        crate::worker::run(cx, "volume", work, move |root, result, cx| {
            let Some(result) = result else { return };
            root.volume_done(op, tab, result, cx);
        });
    }

    /// `tab`: the tab that was active when the operation started.
    fn volume_done(
        &mut self,
        op: VolumeOp,
        tab: u64,
        result: std::io::Result<Option<PathBuf>>,
        cx: &mut Context<Self>,
    ) {
        Shared::get(cx).network().check_now();
        let message = match (&op, result) {
            (VolumeOp::Mount(_), Ok(Some(folder))) => {
                // The mounted volume is shown in the tab it was mounted from; when another tab is shown by now, it
                // stays where it is (the volume is in the navigation pane).
                if self.tabs.strip().active_tab().id() == tab {
                    self.go(folder, cx);
                }
                return;
            }
            (VolumeOp::Mount(device), Err(e)) => (tf!("drive.cannot_mount", device, e), true),
            (VolumeOp::Unmount(path) | VolumeOp::Eject(path), Ok(_)) => {
                self.leave_volume(path, cx);
                // The other windows show it too. This window is left out before `update`: it is being updated
                // already, and a second lease of its root panics.
                let others: Vec<_> = crate::window_list::Windows::get(cx)
                    .list
                    .iter()
                    .filter(|w| w.id != self.id)
                    .filter_map(|w| w.handle.downcast::<Root>())
                    .collect();
                for handle in others {
                    let volume = path.clone();
                    let _ = handle.update(cx, |root, _, cx| root.leave_volume(&volume, cx));
                }
                let name = path.to_string_lossy().into_owned();
                match op {
                    VolumeOp::Eject(_) => (tf!("drive.can_removed_safely_now", name), false),
                    _ => (tf!("drive.was_unmounted", name), false),
                }
            }
            (VolumeOp::Unmount(path) | VolumeOp::Eject(path), Err(e)) => {
                (tf!("drive.cannot_remove", path.to_string_lossy(), e), true)
            }
            (VolumeOp::Mount(_), Ok(None)) => return,
        };
        self.show_message(message.0, message.1, cx);
    }

    /// Every list of this window that showed the removed volume goes to This PC: the active tab, the tabs in the
    /// background and the other halves of split views.
    pub(crate) fn leave_volume(&mut self, volume: &Path, cx: &mut Context<Self>) {
        let case = filemar_platform::current().path_case();
        let this_pc = || filemar_fs::path::Place::this_pc().into_path();
        let active = self.tabs.strip().active();
        let mut changed = false;
        for (index, tab) in self.tabs.strip_mut().tabs_mut().enumerate() {
            if !case.is_under(tab.path(), volume) {
                continue;
            }
            match tab.content().list().cloned() {
                // The active tab navigates (history, terminal); the others only show another folder.
                Some(list) if index == active => list.update(cx, |l, cx| l.navigate(this_pc(), cx)),
                Some(list) => list.update(cx, |l, cx| l.show_folder(this_pc(), cx)),
                // Its list does not exist yet: it starts in This PC.
                None => {}
            }
            if index != active {
                tab.set_path(this_pc());
            }
            changed = true;
        }
        if changed {
            self.tabs.mark_changed();
        }
        cx.notify();
    }

    /// "Mount" for a volume that is not mounted (its device; a row of the navigation pane).
    pub(super) fn mount_entries(device: &str, root: &WeakEntity<Root>) -> Vec<MenuEntry> {
        vec![volume_entry(tr_mark!("drive.mount"), VolumeOp::Mount(device.to_owned()), root)]
    }

    /// "Eject" and "Unmount" for the drive at `path` (navigation pane, This PC), as far as they apply.
    pub(super) fn volume_entries(path: &Path, root: &WeakEntity<Root>, cx: &App) -> Vec<MenuEntry> {
        let shared = Shared::get(cx);
        let snapshot = shared.network().snapshot();
        let mut entries = Vec::new();
        let Some(loc) = snapshot.drives.iter().find(|l| l.path == path) else { return entries };
        if matches!(loc.kind, LocationKind::RemovableDrive | LocationKind::OpticalDrive) {
            entries.push(volume_entry(tr_mark!("drive.eject"), VolumeOp::Eject(path.to_path_buf()), root));
        }
        // The system's root cannot be unmounted; other volumes can (Linux).
        if filemar_platform::current().volumes().is_some() && path != Path::new("/") {
            entries.push(volume_entry(tr_mark!("drive.unmount"), VolumeOp::Unmount(path.to_path_buf()), root));
        }
        entries
    }
}

/// The platform's volume functions; `Unsupported` where the user cannot mount volumes.
fn volumes() -> std::io::Result<&'static dyn filemar_platform::Volumes> {
    filemar_platform::current().volumes().ok_or_else(filemar_platform::unsupported)
}

fn volume_entry(label: &'static str, op: VolumeOp, root: &WeakEntity<Root>) -> MenuEntry {
    let weak = root.clone();
    MenuEntry::item(t(label), move |_, cx| {
        let _ = weak.update(cx, |root, cx| root.volume_op(op.clone(), cx));
    })
}
