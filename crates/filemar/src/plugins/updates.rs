//! Plugin updates: looking up each plugin's `update_url` on a worker (all plugins, or one), and installing a newer
//! version on request (download, checksum, then a [`Change::Install`](super::manage::Change) like adding a
//! plugin). With the setting `check_plugin_updates` the check runs once after the start.

use super::manage::{self, Change};
use super::{Notice, Plugins};
use crate::shared::Shared;
use filemar_core::control::Control;
use filemar_core::tf;
use filemar_core::update::plugin::PluginRelease;
use filemar_core::update::{self, Version};
use filemar_platform::Platform;
use gpui::{App, BorrowAppContext as _};

/// Update files are small; anything larger is not one.
const MAX_TEXT: usize = 1 << 20;

/// What is known about a plugin's updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    Checking,
    UpToDate,
    Available(PluginRelease),
    /// Downloading and unpacking the new version.
    Fetching,
    Failed(String),
}

/// A plugin to check: id, installed version, update file.
struct Job {
    id: String,
    version: Version,
    url: String,
}

impl Plugins {
    /// The plugins with an update file (all, or `only`), marked as being checked.
    fn update_jobs(&mut self, only: Option<&str>) -> Vec<Job> {
        let mut jobs = Vec::new();
        for plugin in &self.installed {
            let Ok(m) = &plugin.manifest else { continue };
            let Some(url) = m.update_url.as_deref().map(str::trim).filter(|u| !u.is_empty()) else { continue };
            if only.is_some_and(|id| id != m.id) || self.updates.get(&m.id) == Some(&UpdateState::Fetching) {
                continue;
            }
            let version = Version::parse(&m.version).unwrap_or_default();
            jobs.push(Job { id: m.id.clone(), version, url: url.to_owned() });
        }
        for job in &jobs {
            self.updates.insert(job.id.clone(), UpdateState::Checking);
        }
        jobs
    }

    /// Whether any plugin can be checked for updates.
    pub fn has_update_urls(&self) -> bool {
        self.installed.iter().any(|p| p.manifest.as_ref().is_ok_and(|m| m.update_url.is_some()))
    }

    /// Forgets updates that are installed now (after a new scan).
    pub(super) fn prune_updates(&mut self) {
        let installed: Vec<(String, Version)> = self
            .installed
            .iter()
            .filter_map(|p| p.manifest.as_ref().ok())
            .map(|m| (m.id.clone(), Version::parse(&m.version).unwrap_or_default()))
            .collect();
        self.updates.retain(|id, state| {
            let Some((_, version)) = installed.iter().find(|(i, _)| i == id) else { return false };
            match state {
                UpdateState::Fetching => false,
                UpdateState::Available(r) => r.version > *version,
                _ => true,
            }
        });
    }

    /// Number of plugins with a newer version.
    pub fn updates_available(&self) -> usize {
        self.updates.values().filter(|s| matches!(s, UpdateState::Available(_))).count()
    }
}

/// Checks plugin `only` (or every plugin) for updates on a worker. `announce`: say in the status bar when updates
/// were found (the check at start).
pub fn check(only: Option<&str>, announce: bool, cx: &mut App) {
    let (jobs, platform) = cx.update_global::<Shared, _>(|s, _| (s.plugins.update_jobs(only), s.platform));
    if jobs.is_empty() {
        return;
    }
    cx.refresh_windows();
    let (tx, rx) = futures::channel::oneshot::channel();
    crate::dialogs::spawn_worker("plugin updates", move || {
        let target = update::target();
        let results: Vec<(String, UpdateState)> = jobs
            .into_iter()
            .map(|job| {
                let state = match lookup(platform, &job, &target) {
                    Ok(Some(release)) => UpdateState::Available(release),
                    Ok(None) => UpdateState::UpToDate,
                    Err(e) => UpdateState::Failed(e),
                };
                (job.id, state)
            })
            .collect();
        let _ = tx.send(results);
    });
    cx.spawn(async move |cx| {
        let Ok(results) = rx.await else { return };
        cx.update(|cx| {
            let found = cx.update_global::<Shared, _>(|s, _| {
                s.plugins.updates.extend(results);
                s.plugins.updates_available()
            });
            if announce && found > 0 {
                let text = tf!("Plugin updates are available ({}): Settings → Plugins.", found);
                super::pump::show(Notice::Status { text, error: false }, cx);
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

fn lookup(platform: &dyn Platform, job: &Job, target: &str) -> Result<Option<PluginRelease>, String> {
    let text = if update::is_web(&job.url) {
        let mut out = Vec::new();
        platform.download(&job.url, &mut Limited(&mut out), &Control::new()).map_err(|e| e.to_string())?;
        String::from_utf8(out).map_err(|e| e.to_string())?
    } else {
        std::fs::read_to_string(&job.url).map_err(|e| e.to_string())?
    };
    update::plugin::parse(&text, &job.url, target, job.version)
}

/// Downloads and installs the newer version of plugin `id` found by [`check`].
pub fn install(id: &str, cx: &mut App) {
    let found = cx.update_global::<Shared, _>(|s, _| {
        let plugins = &mut s.plugins;
        let Some(UpdateState::Available(release)) = plugins.updates.get(id).cloned() else { return None };
        let dir = plugins.installed.iter().find(|p| p.id() == Some(id))?.dir.clone();
        plugins.updates.insert(id.to_owned(), UpdateState::Fetching);
        Some((release, dir, plugins.folder.clone(), s.platform))
    });
    let Some((release, dir, folder, platform)) = found else { return };
    cx.refresh_windows();
    let (tx, rx) = futures::channel::oneshot::channel();
    let owned = id.to_owned();
    crate::dialogs::spawn_worker("plugin update", move || {
        let _ = tx.send(super::package::fetch_update(platform, &release, &owned, &folder));
    });
    let id = id.to_owned();
    cx.spawn(async move |cx| {
        let Ok(staged) = rx.await else { return };
        cx.update(|cx| match staged {
            Ok(staged) => manage::request(Change::Install { staged: Box::new(staged), target: dir }, cx),
            Err(e) => {
                cx.update_global::<Shared, _>(|s, _| {
                    s.plugins.updates.insert(id, UpdateState::Failed(e));
                });
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// A writer that refuses more than [`MAX_TEXT`] bytes.
struct Limited<'a>(&'a mut Vec<u8>);

impl std::io::Write for Limited<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.0.len() + buf.len() > MAX_TEXT {
            return Err(std::io::Error::other("answer too large"));
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
