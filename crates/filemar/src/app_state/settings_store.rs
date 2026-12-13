//! The settings every window reads, and their changes: each change runs the followers the start registered
//! (language, shortcuts, …) and bumps the version every window compares; the settings are written a moment later on
//! the settings file's thread, once for a burst of changes. What another filemar process wrote to the file is
//! joined in when this process writes and when one of its windows is activated: each setting this process did not
//! change since it last saw the file is taken from the file.

use crate::persist::{SettingsFile, SettingsNews};
use filemar_core::settings::Settings;
use filemar_core::store::ConfigDir;
use futures::StreamExt as _;
use gpui::{App, BorrowAppContext as _, Global};
use std::time::Duration;

/// Settings changes within this time are written together (a Ctrl+wheel zoom, clicking through themes).
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// What follows from changed settings in the process. It gets the settings as an argument: the store is lent out
/// while it runs, so [`SettingsStore::read`] would panic there.
type Follower = Box<dyn Fn(&Settings, &mut App)>;

pub(crate) struct SettingsStore {
    settings: Settings,
    /// The file's settings as this process last saw them (read at the start, written, or read after another process
    /// wrote them): a setting the settings have as here is one this process did not change.
    on_disk: Settings,
    file: SettingsFile,
    /// A save is scheduled ([`SAVE_DELAY`]).
    save_pending: bool,
    /// Bumped with every change, so every window can follow it.
    version: u64,
    /// Run after every change, in the order of registration.
    followers: Vec<Follower>,
}

impl Global for SettingsStore {}

impl SettingsStore {
    /// Sets the store with the file's thread for `config_dir`; `on_disk`: the settings as read from the file.
    pub(crate) fn install(settings: Settings, on_disk: Settings, config_dir: ConfigDir, cx: &mut App) {
        let (news, mut heard) = futures::channel::mpsc::unbounded();
        let file = SettingsFile::new(config_dir, filemar_platform::current().path_case(), news);
        cx.set_global(Self { settings, on_disk, file, save_pending: false, version: 0, followers: Vec::new() });
        cx.spawn(async move |cx| {
            while let Some(news) = heard.next().await {
                cx.update(|cx| Self::hear(news, cx));
            }
        })
        .detach();
    }

    /// Reads the file again if another filemar process wrote it (a window was activated).
    pub(crate) fn look(cx: &App) {
        cx.global::<Self>().file.look();
    }

    /// Takes in what the file holds now: the settings this process changed since it last saw the file stay as they
    /// are, the others follow the file.
    fn hear(news: SettingsNews, cx: &mut App) {
        let case = filemar_platform::current().path_case();
        let changed = cx.update_global::<Self, _>(|s, _| {
            let (base, now) = match news {
                // What was written is the base: changes made since then stay.
                SettingsNews::Written { mine, now } => (*mine, *now),
                SettingsNews::Changed(theirs) => (s.on_disk.clone(), *theirs),
            };
            let joined = Settings::joined(&base, &s.settings, &now, case);
            s.on_disk = now;
            if joined == s.settings {
                return false;
            }
            s.settings = joined;
            true
        });
        if changed {
            Self::follow_all(cx);
            cx.refresh_windows();
        }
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

    /// Runs the followers and bumps the version.
    fn follow_all(cx: &mut App) {
        cx.update_global::<Self, _>(|s, cx| {
            for follow in &s.followers {
                follow(&s.settings, cx);
            }
            s.version += 1;
        });
    }

    /// Runs the followers, bumps the version and schedules the save (once for all changes until it runs).
    fn changed(cx: &mut App) {
        Self::follow_all(cx);
        let schedule = cx.update_global::<Self, _>(|s, _| !std::mem::replace(&mut s.save_pending, true));
        if schedule {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(SAVE_DELAY).await;
                cx.update(|cx| cx.update_global::<Self, _>(|s, _| s.send()));
            })
            .detach();
        }
    }

    /// Hands the settings to the file's thread (the scheduled save, or what is pending at the exit).
    fn send(&mut self) {
        if std::mem::take(&mut self.save_pending) {
            self.file.save(self.on_disk.clone(), self.settings.clone());
        }
    }

    /// Writes the pending settings and stops the file's thread (at exit).
    pub(crate) fn finish(cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| {
            s.send();
            s.file.finish();
        });
    }
}
