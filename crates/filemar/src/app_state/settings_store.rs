//! The settings every window reads, and their changes: each change runs the followers the start registered
//! (language, shortcuts, …) and bumps the version every window compares; the settings are written a moment later on
//! the settings file's thread, once for a burst of changes. What another filemar process wrote to the file is
//! joined in when this process writes and when one of its windows is activated: each setting this process did not
//! change since it last saw the file is taken from the file.

use super::notices::StoreNotices;
use crate::persist::{FileNews, FileRecord, SharedRecord};
use filemar_core::settings::Settings;
use filemar_core::store::{ConfigDir, StoredFile};
use futures::StreamExt as _;
use gpui::{App, BorrowAppContext as _, Global};
use std::time::Duration;

/// Settings changes within this time are written together (a Ctrl+wheel zoom, clicking through themes).
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// What follows from changed settings in the process. It gets the settings as an argument: the store is lent out
/// while it runs, so [`SettingsStore::read`] would panic there.
type Follower = Box<dyn Fn(&Settings, &mut App)>;

pub(crate) struct SettingsStore {
    settings: SharedRecord<Settings>,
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
        let case = filemar_platform::current().path_case();
        let settings = SharedRecord::new(settings, on_disk, config_dir, case, news);
        cx.set_global(Self { settings, version: 0, followers: Vec::new() });
        cx.spawn(async move |cx| {
            while let Some(news) = heard.next().await {
                cx.update(|cx| match news {
                    FileNews::Record(record) => Self::hear(record, cx),
                    FileNews::Flawed(report) => StoreNotices::tell(StoredFile::Settings, &report, cx),
                });
            }
        })
        .detach();
    }

    /// Reads the file again if another filemar process wrote it (a window was activated).
    pub(crate) fn look(cx: &App) {
        cx.global::<Self>().settings.look();
    }

    /// Takes in what the file holds now ([`SharedRecord::hear`]).
    fn hear(news: FileRecord<Settings>, cx: &mut App) {
        let case = filemar_platform::current().path_case();
        if cx.update_global::<Self, _>(|s, _| s.settings.hear(news, case)) {
            Self::follow_all(cx);
            cx.refresh_windows();
        }
    }

    pub(crate) fn read(cx: &App) -> &Settings {
        cx.global::<Self>().settings.get()
    }

    /// The settings, when the store is set (code that also runs before the start made it).
    pub(crate) fn try_read(cx: &App) -> Option<&Settings> {
        cx.try_global::<Self>().map(|s| s.settings.get())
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
        let result = cx.update_global::<Self, _>(|s, _| f(s.settings.get_mut()));
        Self::changed(cx);
        result
    }

    /// [`Self::change`] for a change that may turn out to change nothing: `f` says whether it did.
    pub(crate) fn change_if(cx: &mut App, f: impl FnOnce(&mut Settings) -> bool) -> bool {
        let changed = cx.update_global::<Self, _>(|s, _| f(s.settings.get_mut()));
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
                follow(s.settings.get(), cx);
            }
            s.version += 1;
        });
    }

    /// Runs the followers, bumps the version and schedules the save (once for all changes until it runs).
    fn changed(cx: &mut App) {
        Self::follow_all(cx);
        let schedule = cx.update_global::<Self, _>(|s, _| s.settings.mark_changed());
        if schedule {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(SAVE_DELAY).await;
                cx.update(|cx| cx.update_global::<Self, _>(|s, _| s.settings.save()));
            })
            .detach();
        }
    }

    /// Writes the pending settings and stops the file's thread (at exit).
    pub(crate) fn finish(cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| s.settings.finish());
    }
}
