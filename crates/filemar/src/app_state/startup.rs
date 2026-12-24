//! The start and the exit of the process's shared state: the stores and services every window uses are made and
//! connected here in one visible order, and finished here at the exit. No constructor starts anything on its own.
//! [`install`] is the one place that sets process-wide state: the UI language and date format, the remote hub, the
//! UI font, the notice channel, the platform's failure outlet, the theme's settings source and the app's GPUI
//! globals. What is not set here is made on demand where it is used (`default_global`, or an `ensure` of its
//! module), or read with `try_global`; nothing reads a global with `global` before this ran.

use super::discovery::Discovery;
use super::notices::StoreNotices;
use super::office_store::OfficeStore;
use super::session_store::SessionStore;
use super::settings_store::SettingsStore;
use super::view_prefs::ViewPrefsStore;
use crate::commands::keymap;
use crate::network::NetworkMonitor;
use crate::tag_index::TagIndexService;
use crate::update::Updater;
use filemar_core::machine::FontFamily;
use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::store::ConfigDir;
use filemar_ui_base::worker::Repaint;
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;
use std::sync::Arc;

/// What the start read before the event loop ran.
pub(crate) struct Start {
    pub(crate) settings: Settings,
    /// The settings as read from the file, before the start filled in what it fills in (the default tags).
    pub(crate) settings_on_disk: Settings,
    pub(crate) session: Session,
    pub(crate) config_dir: ConfigDir,
    /// Another filemar process owns the session (single instance off).
    pub(crate) separate: bool,
    /// Wakes the UI thread from the services' threads.
    pub(crate) repaint: Repaint,
    /// The UI font's family (`None`: GPUI's default).
    pub(crate) font: Option<FontFamily>,
    /// The process this one replaced (a restart), whose update files are leftovers once it quits.
    pub(crate) replaced_pid: Option<filemar_fs::ids::Pid>,
}

/// Makes the shared state and starts the services.
pub(crate) fn install(start: Start, cx: &mut App) {
    let Start { mut settings, settings_on_disk, session, config_dir, separate, repaint, font, replaced_pid } = start;
    let platform = filemar_platform::current();
    cx.set_global(keymap::Keymap::new(&settings.shortcuts));
    // A control or field a navigation key reaches is moved into view by the scroll areas around it.
    gpui_focus::init(cx);
    cx.set_global(super::lanes::WorkerLanes::new());
    let discovery = Discovery::start(platform, config_dir.clone());
    crate::commands::set_platform();
    filemar_ui_base::format::apply_locale(&settings, discovery.system_language());
    // The first start names the default tags in the UI language; they are saved with the next change.
    settings.list.tags.get_or_insert_with(filemar_core::tags::TagList::defaults);
    cx.set_global(discovery);
    cx.set_global(Updater::new(&settings));
    connect_remote(repaint.clone());
    let network = NetworkMonitor::start(repaint.clone());
    network.set_pair_folders(pair_folders(&settings));
    cx.set_global(network);
    ViewPrefsStore::set(&settings, cx);
    SettingsStore::install(settings, settings_on_disk, config_dir.clone(), cx);
    cx.set_global(SessionStore::new(session, config_dir.clone(), separate));
    cx.set_global(TagIndexService::start(config_dir.clone(), platform.path_case()));
    cx.set_global(StoreNotices::default());
    OfficeStore::install(config_dir, platform.path_case(), cx);
    // What follows from a settings change, in this order.
    SettingsStore::follow(cx, |s, cx| filemar_ui_base::format::apply_locale(s, Discovery::get(cx).system_language()));
    SettingsStore::follow(cx, |s, cx| keymap::apply(&s.shortcuts, cx));
    SettingsStore::follow(cx, |s, cx| NetworkMonitor::get(cx).set_pair_folders(pair_folders(s)));
    SettingsStore::follow(cx, |s, cx| Updater::get(cx).configure(s));
    SettingsStore::follow(cx, ViewPrefsStore::set);
    filemar_ui_base::theme::read_settings_with(SettingsStore::try_read, cx);
    filemar_ui_base::theme::load_system_accent(cx);
    filemar_ui_base::theme::set_ui_font(font.as_ref());
    gpui_text_input::set_field_host(crate::widgets::AppFields, cx);
    gpui_popup_menu::set_menu_host(crate::widgets::AppMenus, cx);
    crate::app::system_menu::install(cx);
    crate::window_list::init(font, cx);
    crate::window_list::set_process(&crate::runner::link::ThisProcess, cx);
    crate::ops::install(cx);
    crate::icons::Icons::start(cx);
    // Where the services' news goes: the windows' notices and dialogs.
    filemar_ui_base::notice::start(crate::windows::show_notice, cx);
    filemar_platform::on_failure(filemar_ui_base::notice::failure);
    crate::remote_files::start(crate::windows::ask_upload, cx);
    crate::ops::card::on_details(crate::app::compare_files::show_compare_result, cx);
    crate::watch::on_every_change(crate::windows::folder_changed, cx);
    crate::drop::set_host(&crate::app::dnd::WindowDrops, cx);
    filemar_view_office::disk::set_disk(&crate::app::office_disk::WindowDisk, cx);
    filemar_view_office::clockwork::start(&crate::app::view_host::HOST, cx);
    SettingsStore::follow(cx, |s, cx| filemar_view_office::clockwork::set_up(&s.views, cx));
    crate::list::budget::count_shown_with(crate::windows::shown_lists, cx);
    // Update checks start 20 s after the start and wake every window when their state changes.
    Updater::get(cx).start(Box::new(move || repaint()), replaced_pid);
}

/// Writes what is pending and stops the saver threads and the tag index (at exit).
pub(crate) fn finish(cx: &mut App) {
    // It writes to the office and the settings.
    filemar_view_office::clockwork::finish(cx);
    SettingsStore::finish(cx);
    SessionStore::finish(cx);
    OfficeStore::finish(cx);
    cx.update_global::<TagIndexService, _>(|t, _| t.finish());
}

/// Builds the remote hub: SFTP logins ask the user's SSH agent, servers coming and going redraw the windows (the
/// navigation pane's Network section), and its diagnostics go to the log.
fn connect_remote(repaint: Repaint) {
    filemar_remote::install(filemar_remote::HubConfig {
        env: filemar_remote::Env::system(),
        agent: Some(Arc::new(SystemAgent)),
        on_change: Some(Box::new(move || repaint())),
        log: Box::new(filemar_ui_base::trace::log),
    });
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
fn pair_folders(settings: &Settings) -> Vec<PathBuf> {
    let pairs = &settings.tools.cloud.rsync.pairs;
    pairs.iter().filter_map(|p| p.local.as_ref()).map(|p| p.to_path_buf()).collect()
}
