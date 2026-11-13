//! Installing, replacing and removing plugins while filemar runs. Files of a loaded plugin cannot be swapped
//! (Windows locks the library; Linux keeps a Rust library mapped after unloading it), so every change first stops
//! the plugin host: the change waits for [`HostEvent::Idle`](filemar_plugin_host::client::HostEvent::Idle), then a
//! worker changes the files and scans the plugin folders again, and the host starts with the new set. Changes
//! requested meanwhile queue up and run in the same pause.

use super::package::{self, Staged};
use super::{Notice, Plugins};
use crate::shared::Shared;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;

/// A change of the installed plugins.
pub enum Change {
    /// Puts a staged plugin in place at `target` (its installed folder, or a new one).
    Install { staged: Box<Staged>, target: PathBuf },
    /// Moves an installed plugin to the trash.
    Remove { dir: PathBuf, name: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    None,
    /// Waiting for the host to stop.
    Stopping,
    /// A worker changes the files.
    Running,
}

/// The queued changes.
#[derive(Default)]
pub struct Changes {
    queue: Vec<Change>,
    phase: Phase,
}

impl Changes {
    /// True while the host must stay off.
    pub fn holds_host(&self) -> bool {
        self.phase != Phase::None
    }

    /// True while a change waits or runs (the settings page shows it).
    pub fn busy(&self) -> bool {
        self.holds_host()
    }
}

impl Plugins {
    /// Queues `change`; true if it can run at once (no host to stop first).
    fn queue_change(&mut self, change: Change) -> bool {
        self.changes.queue.push(change);
        if self.changes.phase != Phase::None {
            return false;
        }
        match &self.host {
            Some(host) => {
                self.changes.phase = Phase::Stopping;
                host.set_plugins(Vec::new());
                false
            }
            None => {
                self.changes.phase = Phase::Running;
                true
            }
        }
    }

    /// The host answered `Idle`: the queued changes can run.
    pub(super) fn host_idle(&mut self) -> Option<Notice> {
        (self.changes.phase == Phase::Stopping).then(|| {
            self.changes.phase = Phase::Running;
            Notice::RunChanges
        })
    }
}

/// Requests `change`; it runs once the plugin host stopped.
pub fn request(change: Change, cx: &mut App) {
    let now = cx.update_global::<Shared, _>(|s, _| s.plugins.queue_change(change));
    if now {
        run(cx);
    }
    cx.refresh_windows();
}

/// Runs the queued changes on a worker, then scans the plugin folder and starts the plugins again.
pub(super) fn run(cx: &mut App) {
    let (changes, folder, bundled, platform) = cx.update_global::<Shared, _>(|s, _| {
        let plugins = &mut s.plugins;
        (std::mem::take(&mut plugins.changes.queue), plugins.folder.clone(), plugins.bundled_folder.clone(), s.platform)
    });
    let (tx, rx) = futures::channel::oneshot::channel();
    crate::dialogs::spawn_worker("plugin change", move || {
        let messages: Vec<(String, bool)> = changes
            .into_iter()
            .map(|change| match change {
                Change::Install { staged, target } => {
                    let (name, version) = (staged.manifest.name.clone(), staged.manifest.version.clone());
                    match package::install(*staged, &target) {
                        Ok(()) => (tf!("“{}” {} is installed.", name, version), false),
                        Err(e) => (tf!("“{}” could not be installed: {}", name, e), true),
                    }
                }
                Change::Remove { dir, name } => match package::remove(platform, &dir) {
                    Ok(()) => (tf!("“{}” was moved to the trash.", name), false),
                    Err(e) => (tf!("“{}” could not be removed: {}", name, e), true),
                },
            })
            .collect();
        let _ = tx.send((messages, super::bundled::scan(&folder, bundled.as_deref())));
    });
    cx.spawn(async move |cx| {
        let Ok((messages, scanned)) = rx.await else {
            // The worker did not start (`spawn_worker` told the user why): nothing changed, the plugins run again.
            cx.update(|cx| {
                cx.update_global::<Shared, _>(|s, _| {
                    s.plugins.changes.phase = Phase::None;
                    s.plugins.message = Some((t("The change could not be applied.").to_owned(), true));
                    s.plugins.sync(&s.settings);
                });
                cx.refresh_windows();
            });
            return;
        };
        cx.update(|cx| {
            let more = cx.update_global::<Shared, _>(|s, _| {
                let plugins = &mut s.plugins;
                plugins.message = messages.iter().rev().find(|(_, error)| *error).or(messages.last()).cloned();
                if !plugins.changes.queue.is_empty() {
                    return true;
                }
                plugins.changes.phase = Phase::None;
                plugins.set_scan(scanned, &s.settings);
                false
            });
            if more {
                run(cx);
            }
            cx.refresh_windows();
        });
    })
    .detach();
}
