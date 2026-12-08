//! The settings every window reads, and their changes: each change runs the followers the start registered
//! (language, shortcuts, …) and bumps the version every window compares; the settings are written a moment later on
//! the saver thread, once for a burst of changes.

use crate::persist::{self, Saver};
use filemar_core::settings::Settings;
use filemar_core::store::ConfigDir;
use gpui::{App, BorrowAppContext as _, Global};
use std::time::Duration;

/// Settings changes within this time are written together (a Ctrl+wheel zoom, clicking through themes).
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// What follows from changed settings in the process. It gets the settings as an argument: the store is lent out
/// while it runs, so [`SettingsStore::read`] would panic there.
type Follower = Box<dyn Fn(&Settings, &mut App)>;

pub(crate) struct SettingsStore {
    settings: Settings,
    saver: Saver<Settings>,
    /// A save is scheduled ([`SAVE_DELAY`]).
    save_pending: bool,
    /// Bumped with every change, so every window can follow it.
    version: u64,
    /// Run after every change, in the order of registration.
    followers: Vec<Follower>,
}

impl Global for SettingsStore {}

impl SettingsStore {
    /// Starts the saver thread for `config_dir`.
    pub(crate) fn new(settings: Settings, config_dir: ConfigDir) -> Self {
        let saver = persist::Saver::new(config_dir);
        Self { settings, saver, save_pending: false, version: 0, followers: Vec::new() }
    }

    pub(crate) fn read(cx: &App) -> &Settings {
        &cx.global::<Self>().settings
    }

    /// The settings, when the store is set (code that also runs before the start made it).
    pub(crate) fn try_read(cx: &App) -> Option<&Settings> {
        cx.try_global::<Self>().map(|s| &s.settings)
    }

    /// Changes with every settings change ([`Self::change`]): views compare it to follow the settings.
    pub(crate) fn version(cx: &App) -> u64 {
        cx.global::<Self>().version
    }

    /// Runs `f` after every change, in the order of registration.
    pub(crate) fn follow(cx: &mut App, f: impl Fn(&Settings, &mut App) + 'static) {
        cx.global_mut::<Self>().followers.push(Box::new(f));
    }

    /// Changes the settings with `f` and runs the followers. Every window follows with its next frame (the version
    /// changes; use [`Self::update`] where nothing else redraws them). The settings are written a moment later on
    /// the saver thread: the changes until then are written once ([`SAVE_DELAY`]).
    pub(crate) fn change<R>(cx: &mut App, f: impl FnOnce(&mut Settings) -> R) -> R {
        let result = cx.update_global::<Self, _>(|s, _| f(&mut s.settings));
        Self::changed(cx);
        result
    }

    /// [`Self::change`] for a change that may turn out to change nothing: `f` says whether it did.
    pub(crate) fn change_if(cx: &mut App, f: impl FnOnce(&mut Settings) -> bool) -> bool {
        let changed = cx.update_global::<Self, _>(|s, _| f(&mut s.settings));
        if changed {
            Self::changed(cx);
        }
        changed
    }

    /// Changes the settings ([`Self::change`]) and redraws every window.
    pub(crate) fn update(cx: &mut App, f: impl FnOnce(&mut Settings)) {
        Self::change(cx, f);
        cx.refresh_windows();
    }

    /// Runs the followers, bumps the version and schedules the save (once for all changes until it runs).
    fn changed(cx: &mut App) {
        let schedule = cx.update_global::<Self, _>(|s, cx| {
            for follow in &s.followers {
                follow(&s.settings, cx);
            }
            s.version += 1;
            !std::mem::replace(&mut s.save_pending, true)
        });
        if schedule {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(SAVE_DELAY).await;
                cx.update(|cx| cx.update_global::<Self, _>(|s, _| s.send()));
            })
            .detach();
        }
    }

    /// Hands the settings to the saver thread (the scheduled save, or what is pending at the exit).
    fn send(&mut self) {
        if std::mem::take(&mut self.save_pending) {
            self.saver.send(self.settings.clone());
        }
    }

    /// Writes the pending settings and stops the saver thread (at exit).
    pub(crate) fn finish(cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| {
            s.send();
            s.saver.finish();
        });
    }
}
