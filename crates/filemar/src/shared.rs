//! State shared by all windows of the process, as a GPUI global: settings and the session (closed windows, recent
//! folders). Read it with
//! [`Shared::get`]; change the settings with [`Shared::change_settings`] (written a moment later on the saver
//! thread, once for a burst of changes) and the session with [`Shared::change_session`].

use crate::persist::{self, Saver};
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use gpui::{App, BorrowAppContext as _, Global};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Settings changes within this time are written together (a Ctrl+wheel zoom, clicking through themes).
const SETTINGS_SAVE_DELAY: Duration = Duration::from_millis(500);

pub(crate) struct Shared {
    settings: Settings,
    settings_saver: Saver<Settings>,
    /// A settings save is scheduled ([`SETTINGS_SAVE_DELAY`]).
    settings_save_pending: bool,
    /// Bumped with every settings change, so every window can follow it.
    settings_version: u64,
    /// Closed windows, recent folders and tab sessions; `windows` is filled when the session is saved.
    session: Session,
    session_saver: Saver<Session>,
    /// Another filemar process owns the session (single instance off): this one never writes `session.json`.
    separate: bool,
}

impl Global for Shared {}

impl Shared {
    pub(crate) fn new(
        mut settings: Settings,
        session: Session,
        config_dir: PathBuf,
        system_language: &str,
        repaint: filemar_ui_base::worker::Repaint,
    ) -> Self {
        crate::commands::set_platform();
        apply_global(&settings, system_language);
        // The first start names Finder's color tags in the UI language; they are saved with the next change.
        settings.tags.get_or_insert_with(filemar_core::tags::defaults);
        // SFTP logins ask the user's SSH agent; servers coming and going redraw the windows (the navigation pane's
        // Network section).
        filemar_remote::hub().use_agent(Arc::new(SystemAgent));
        filemar_remote::hub().on_change(move || repaint());
        Self {
            settings,
            settings_saver: persist::settings_saver(config_dir.clone()),
            settings_save_pending: false,
            settings_version: 0,
            session,
            session_saver: persist::session_saver(config_dir),
            separate: false,
        }
    }

    pub(crate) fn get(cx: &App) -> &Shared {
        cx.global::<Shared>()
    }

    pub(crate) fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes with every settings change ([`Self::change_settings`]): views compare it to follow the settings.
    pub(crate) fn settings_version(&self) -> u64 {
        self.settings_version
    }

    pub(crate) fn session(&self) -> &Session {
        &self.session
    }

    /// Another filemar process owns the session (single instance off).
    pub(crate) fn is_separate(&self) -> bool {
        self.separate
    }

    /// Changes the settings with `f` and applies what follows from them in the process (language and dates,
    /// shortcuts, the sync pairs' folders, update checks). Every window follows with its next frame (the settings'
    /// version changes; call `cx.refresh_windows()` where nothing else redraws them). The settings are written a
    /// moment later on the saver thread: the changes until then are written once ([`SETTINGS_SAVE_DELAY`]).
    pub(crate) fn change_settings<R>(cx: &mut App, f: impl FnOnce(&mut Settings) -> R) -> R {
        let result = cx.update_global::<Shared, _>(|s, _| f(&mut s.settings));
        Self::settings_changed(cx);
        result
    }

    /// [`Self::change_settings`] for a change that may turn out to change nothing: `f` says whether it did.
    pub(crate) fn change_settings_if(cx: &mut App, f: impl FnOnce(&mut Settings) -> bool) -> bool {
        let changed = cx.update_global::<Shared, _>(|s, _| f(&mut s.settings));
        if changed {
            Self::settings_changed(cx);
        }
        changed
    }

    /// Applies changed settings and schedules their save (once for all changes until it runs).
    fn settings_changed(cx: &mut App) {
        let schedule = cx.update_global::<Shared, _>(|s, cx| {
            s.apply_settings(cx);
            !std::mem::replace(&mut s.settings_save_pending, true)
        });
        if schedule {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(SETTINGS_SAVE_DELAY).await;
                cx.update(|cx| cx.update_global::<Shared, _>(|s, _| s.send_settings()));
            })
            .detach();
        }
    }

    /// Changes the session with `f`. It is written with the next session save (`window_list::schedule_save`,
    /// [`Self::save_session`] or the exit).
    pub(crate) fn change_session<R>(cx: &mut App, f: impl FnOnce(&mut Session) -> R) -> R {
        cx.update_global::<Shared, _>(|s, _| f(&mut s.session))
    }

    /// What follows from changed settings in the process; the version tells every window.
    fn apply_settings(&mut self, cx: &mut App) {
        apply_global(&self.settings, crate::app_state::discovery::Discovery::get(cx).system_language());
        crate::commands::keymap::apply(&self.settings.shortcuts, cx);
        crate::network::NetworkMonitor::get(cx).set_pair_folders(pair_folders(&self.settings));
        crate::update::Updater::get(cx).configure(&self.settings);
        self.settings_version += 1;
    }

    /// Hands the settings to the saver thread (the scheduled save, or what is pending at the exit).
    fn send_settings(&mut self) {
        if std::mem::take(&mut self.settings_save_pending) {
            self.settings_saver.send(self.settings.clone());
        }
    }

    /// Another filemar process owns the session (single instance off): this one neither restores nor saves it.
    pub(crate) fn separate(&mut self) {
        self.separate = true;
        self.session_saver.disable();
    }

    /// Writes the session in the background.
    pub(crate) fn save_session(cx: &mut App) {
        cx.update_global::<Shared, _>(|s, _| s.session_saver.send(s.session.clone()));
    }

    /// Writes the pending settings and the session and stops the saver threads (at exit).
    pub(crate) fn finish(cx: &mut App) {
        cx.update_global::<Shared, _>(|s, _| {
            s.send_settings();
            s.session_saver.send(s.session.clone());
            s.session_saver.finish();
            s.settings_saver.finish();
        });
    }

    /// Records a visited folder for the recent folders list.
    pub(crate) fn visited(folder: &std::path::Path, cx: &mut App) {
        let case = filemar_platform::current().path_case();
        Self::change_session(cx, |s| s.recent_folders.visit(&folder.to_string_lossy(), case));
    }
}

/// Changes the settings ([`Shared::change_settings`]) and redraws every window.
pub(crate) fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    Shared::change_settings(cx, f);
    cx.refresh_windows();
}

/// remote's way to the SSH agent: the platform's connection (Linux `SSH_AUTH_SOCK`, Windows the OpenSSH agent's
/// pipe).
struct SystemAgent;

impl filemar_remote::AgentSocket for SystemAgent {
    fn connect(&self) -> std::io::Result<Box<dyn filemar_remote::AgentStream>> {
        Ok(Box::new(filemar_platform::current().network().ssh_agent()?))
    }
}

/// The rsync pairs' local folders (the network monitor tells which are missing).
pub(crate) fn pair_folders(settings: &Settings) -> Vec<PathBuf> {
    let pairs = &settings.cloud.rsync.pairs;
    pairs.iter().filter(|p| !p.local.is_empty()).map(|p| PathBuf::from(&p.local)).collect()
}

/// Settings that live in process-wide state: the UI language and the date format.
fn apply_global(settings: &Settings, system_language: &str) {
    use filemar_i18n::{self as i18n, Language};
    let language = Language::resolve(&settings.language, system_language);
    i18n::set_language(language);
    filemar_fs::listing::set_date_format(filemar_fs::listing::DateFormat::new(&settings.dates, language));
}
