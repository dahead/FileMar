//! Brings the plugin host's events to the UI thread (the host's supervisor calls back on a thread of its own) and
//! shows the user what concerns them: a plugin turned off after a crash or a hang, a failed command, a plugin that
//! did not start.
//!
//! The events that piled up since the last wake-up are taken in one go ([`BATCH`] at most): the shared state then
//! changes once for all of them – every window and list hears of it once – and the windows are refreshed once.
//! Log lines, finished calls, queries and actions leave the shared state alone (`journal.rs`).

use super::Notice;
use crate::shared::Shared;
use crate::windows::Windows;
use filemar_core::settings::PluginOff;
use filemar_plugin_host::client::{HostEvent, LossCause};
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{App, BorrowAppContext as _};

/// At most this many events are taken in one update (the rest follow at once in the next).
const BATCH: usize = 256;

/// Hands the host's events to the UI thread; callable from any thread.
#[derive(Clone)]
pub struct EventSender(UnboundedSender<HostEvent>);

impl EventSender {
    pub fn send(&self, event: HostEvent) {
        let _ = self.0.unbounded_send(event);
    }
}

/// Starts the plugins of this process: scans the plugin folders on a worker, then runs those that are on. The
/// self-test runs without plugins, except its group `plugins` (the fault plugin, `bench/plugin_setup.rs`).
pub fn start(cx: &mut App) {
    let (tx, mut rx) = unbounded();
    super::vfs::opened::ui::start(cx);
    super::surfaces::nodes::set_waker(crate::shared::repaint_waker(cx));
    let (folder, bundled) = cx.update_global::<Shared, _>(|s, _| {
        super::waits::set_events(Some(EventSender(tx.clone())));
        s.plugins.events = Some(EventSender(tx));
        (s.plugins.folder.clone(), s.plugins.bundled_folder.clone())
    });
    let (scan_tx, scan_rx) = futures::channel::oneshot::channel();
    let spawned = std::thread::Builder::new().name("plugin scan".into()).spawn(move || {
        super::package::clean_leftovers(&folder);
        let _ = scan_tx.send(super::bundled::scan(&folder, bundled.as_deref()));
    });
    if let Err(e) = spawned {
        crate::notice::error(filemar_core::tf!("The plugins cannot be read: {}", e));
        return;
    }
    cx.spawn(async move |cx| {
        let Ok(scanned) = scan_rx.await else { return };
        cx.update(|cx| {
            let check = cx.update_global::<Shared, _>(|s, _| {
                s.plugins.set_scan(scanned, &s.settings);
                s.settings.check_plugin_updates
            });
            if check {
                super::updates::check(None, true, cx);
            }
        });
        while let Some(first) = rx.next().await {
            let mut batch = vec![first];
            while batch.len() < BATCH
                && let Ok(event) = rx.try_recv()
            {
                batch.push(event);
            }
            cx.update(|cx| handle(batch, cx));
        }
    })
    .detach();
}

/// Turns plugin `id` on (again: after the user turned it off, or after it crashed or hung the host).
pub fn turn_on(id: &str, cx: &mut App) {
    cx.update_global::<Shared, _>(|s, _| {
        let mut changed = s.settings.plugins_off.remove(id).is_some();
        if s.plugins.ships(id) {
            changed |= s.settings.plugins_on.insert(id.to_owned());
        }
        if changed {
            s.save_settings();
        }
        s.plugins.sync(&s.settings);
    });
    cx.refresh_windows();
}

/// Turns plugin `id` off (Settings → Plugins); it stays off across restarts.
pub fn turn_off(id: &str, cx: &mut App) {
    cx.update_global::<Shared, _>(|s, _| {
        s.settings.plugins_off.insert(id.to_owned(), PluginOff::User);
        s.settings.plugins_on.remove(id);
        s.save_settings();
        s.plugins.sync(&s.settings);
    });
    cx.refresh_windows();
}

/// Takes a batch of the host's events, in order.
fn handle(batch: Vec<HostEvent>, cx: &mut App) {
    let (mut repaint, mut logged, mut images) = (false, false, false);
    for event in batch {
        let notice = match Shared::get(cx).plugins.take_quiet(event, &mut logged) {
            super::Taken::Quiet(notice) => notice,
            super::Taken::Loud(event) => cx.update_global::<Shared, _>(|s, _| {
                let notice = s.plugins.apply(event);
                if let Some(Notice::Disabled { id, cause, .. }) = &notice {
                    let why = match cause {
                        LossCause::Crash => PluginOff::Crashed,
                        LossCause::Hang => PluginOff::Hung,
                    };
                    s.settings.plugins_off.insert(id.clone(), why);
                    s.save_settings();
                }
                images |= s.plugins.take_images_changed();
                notice
            }),
        };
        if let Some(notice) = notice {
            // Columns, marks, icons, folder data, status items or progress may have changed with it.
            repaint |= !matches!(notice, Notice::CallFailed { .. } | Notice::Query { .. });
            show(notice, cx);
        }
    }
    if logged {
        cx.set_global(super::LogsChanged);
    }
    if images && cx.has_global::<crate::icons::Icons>() {
        cx.update_global::<crate::icons::Icons, _>(|icons, _| icons.clear());
        repaint = true;
    }
    if repaint {
        cx.refresh_windows();
    }
}

/// Shows `notice` in the window it concerns (else the most recently used one).
pub fn show(notice: Notice, cx: &mut App) {
    let windows = Windows::get(cx);
    let recent = windows.focus_order.last().and_then(|id| windows.handle_of(id));
    match notice {
        Notice::Disabled { id, name, cause } => {
            if let Some(handle) = recent {
                let _ = handle.update(cx, |root, window, cx| root.plugin_disabled(id, name, cause, window, cx));
            }
        }
        Notice::CallFailed { window, text } => {
            if let Some(handle) = windows.handle_of(&window).or(recent) {
                let _ = handle.update(cx, |root, _, cx| root.show_message(text, true, cx));
            }
        }
        Notice::Status { text, error } => {
            if let Some(handle) = recent {
                let _ = handle.update(cx, |root, _, cx| root.show_message(text, error, cx));
            }
        }
        Notice::RunChanges => super::manage::run(cx),
        Notice::VirtualFolder(plugin) => {
            let of_plugin = move |p: &std::path::Path| {
                filemar_core::virtual_folder::plugin_folder(p).is_some_and(|f| f.plugin == plugin)
            };
            refresh_everywhere(&of_plugin, cx);
        }
        Notice::Repaint => {}
        Notice::EntriesChanged { plugin: _, path, added, changed, removed } => {
            crate::list::vfs_changes::apply(&path, &added, &changed, &removed, cx);
        }
        Notice::LevelChanged { plugin: _, path, selected } => {
            crate::list::level::described(path.as_deref(), &selected, cx);
        }
        Notice::Query { plugin, query, request } => super::queries::answer(&plugin, query, request, cx),
        Notice::Action { plugin, action } => super::actions::run(plugin, action, cx),
        Notice::FolderEvents(plugin) => {
            let mut folders: Vec<std::path::PathBuf> = Windows::get(cx)
                .list
                .iter()
                .map(|w| w.handle)
                .filter_map(|handle| handle.read_with(cx, |root, cx| root.plugin_folders(cx)).ok())
                .flatten()
                .collect();
            // A folder shown in several lists is told once.
            folders.sort_unstable();
            folders.dedup();
            let plugins = &crate::shared::Shared::get(cx).plugins;
            for folder in folders {
                plugins.folder_event_to(&plugin, &folder, filemar_plugin_api::abi::FOLDER_SHOWN, Vec::new());
            }
        }
    }
}

/// Reads the lists of every window showing a folder `wanted` accepts again.
pub fn refresh_everywhere(wanted: &dyn Fn(&std::path::Path) -> bool, cx: &mut App) {
    let handles: Vec<_> = Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for handle in handles {
        let _ = handle.update(cx, |root, _, cx| root.refresh_lists_where(wanted, cx));
    }
}
