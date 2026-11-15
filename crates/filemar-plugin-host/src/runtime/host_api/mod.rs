//! The host's side of the plugin ABI: the functions behind `FmHostApi`, one [`HostContext`] per plugin.
//! Registering contributions is [`register`] and [`ui`] (ids in [`registry`]), events and folder data [`folders`],
//! translations [`strings`], information [`info`], actions [`actions`], navigation pane sections and virtual folders
//! [`places`]; API 0.5's selection [`select`], file operations [`ops`], tabs and windows [`tabs`] and general
//! actions [`general`].

mod actions;
mod args;
mod canvas;
mod file_answers;
mod folder_parts;
mod folders;
mod form;
mod general;
mod info;
mod job_start;
mod jobs;
mod level;
mod node;
mod node_list;
mod operations;
mod ops;
mod per_place;
mod places;
mod register;
mod registry;
mod secrets;
mod select;
mod stream;
mod strings;
mod surface;
mod tab_calls;
mod tabs;
mod ui;

pub use jobs::JobTopic;
pub use registry::Registry;

pub(super) use args::read;
use args::{
    context, id, list_ref, list_ref_value, optional_id, required, required_texts, status, text, texts, write_out,
};

use crate::protocol::{Action, Contribution, FromHost, LogLevel, PluginKey, Query, QueryId, Reply, Theme};
use filemar_plugin_api::abi::{self, FmHostApi, FmStatus, FmStr, LOG_DEBUG, LOG_ERROR, LOG_INFO, LOG_WARN};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, SyncSender, sync_channel};
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock};
use std::time::Duration;
use strings::Strings;

/// What every plugin of the host shares: queries waiting for filemar's reply, the next id for queries, dialogs,
/// operations and progress cards, the progress cards the user cancelled and the jobs filemar cancelled.
#[derive(Default)]
pub struct HostShared {
    queries: Mutex<HashMap<QueryId, SyncSender<Reply>>>,
    next_id: AtomicU64,
    cancelled: Mutex<HashSet<u64>>,
    /// The jobs cancelled last ([`CANCELLED_JOBS`] at most).
    cancelled_jobs: Mutex<VecDeque<u64>>,
}

/// So many cancelled jobs are remembered: a read made for one of them ends at once.
const CANCELLED_JOBS: usize = 4096;
/// How often a query waiting for filemar looks whether it should still wait.
const QUERY_POLL: Duration = Duration::from_millis(100);

impl HostShared {
    /// A new id (never 0) for a query, dialog, operation or progress card.
    fn new_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Hands filemar's reply to the query waiting for it (dropped if it gave up).
    pub fn reply(&self, query: QueryId, reply: Reply) {
        if let Some(waiting) = lock(&self.queries).remove(&query) {
            let _ = waiting.try_send(reply);
        }
    }

    /// The user cancelled progress card `id`.
    pub fn cancel(&self, id: u64) {
        lock(&self.cancelled).insert(id);
    }

    /// filemar cancelled the job `job`.
    pub fn cancel_job(&self, job: u64) {
        let mut jobs = lock(&self.cancelled_jobs);
        if jobs.len() == CANCELLED_JOBS {
            jobs.pop_front();
        }
        jobs.push_back(job);
    }

    /// Whether filemar cancelled the job `job` (0: no job).
    fn job_cancelled(&self, job: u64) -> bool {
        job != 0 && lock(&self.cancelled_jobs).contains(&job)
    }
}

/// What the host knows about one loaded plugin; `FmHostApi::host` points to it.
///
/// It is never freed while the host runs (see `worker::Running`): a thread the plugin left running may still call
/// the host after `shutdown`. [`HostContext::close`] makes such calls do nothing.
pub struct HostContext {
    plugin: PluginKey,
    /// The manifest's id.
    id: String,
    storage_dir: String,
    app_version: String,
    /// `None` once the plugin is shut down.
    out: RwLock<Option<Sender<FromHost>>>,
    registry: Mutex<Registry>,
    strings: Strings,
    theme: Mutex<Theme>,
    /// Setting id → value the user (or the plugin) set.
    settings: Mutex<HashMap<String, String>>,
    /// `EVENT_*` flags the plugin subscribed to.
    subscribed: AtomicU32,
    /// Minor API version the plugin was built for.
    api_minor: u16,
    shared: std::sync::Arc<HostShared>,
    /// The jobs whose answer is still to come, with their topics.
    jobs: Mutex<HashMap<u64, jobs::JobTopic>>,
    /// The jobs the plugin started itself: its own work and the file operations it asked for.
    started: Mutex<HashMap<u64, job_start::Started>>,
    /// The thread that runs the plugin's calls (the one the context is made on).
    thread: std::thread::ThreadId,
    /// The plugin's heartbeat: every host function it calls is a sign of life.
    pub(super) pulse: std::sync::Arc<super::pulse::Pulse>,
}

/// What [`HostContext::new`] needs.
pub struct ContextSpec {
    pub plugin: PluginKey,
    /// The manifest's id.
    pub id: String,
    pub storage_dir: String,
    /// The plugin's folder (translations in `i18n/`).
    pub plugin_dir: std::path::PathBuf,
    pub language: String,
    pub app_version: String,
    pub theme: Theme,
    pub settings: Vec<(String, String)>,
    /// Minor API version the plugin was built for.
    pub api_minor: u16,
    pub pulse: std::sync::Arc<super::pulse::Pulse>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl HostContext {
    pub fn new(spec: ContextSpec, out: Sender<FromHost>, shared: std::sync::Arc<HostShared>) -> HostContext {
        HostContext {
            plugin: spec.plugin,
            id: spec.id,
            storage_dir: spec.storage_dir,
            app_version: spec.app_version,
            out: RwLock::new(Some(out)),
            registry: Mutex::default(),
            strings: Strings::new(spec.plugin_dir, &spec.language),
            theme: Mutex::new(spec.theme),
            settings: Mutex::new(spec.settings.into_iter().collect()),
            subscribed: AtomicU32::new(0),
            api_minor: spec.api_minor,
            shared,
            jobs: Mutex::default(),
            started: Mutex::default(),
            thread: std::thread::current().id(),
            pulse: spec.pulse,
        }
    }

    /// The function table handed to the plugin; valid while `self` is.
    pub fn table(&self) -> FmHostApi {
        FmHostApi {
            size: size_of::<FmHostApi>(),
            api_major: abi::API_MAJOR,
            api_minor: abi::API_MINOR,
            host: std::ptr::from_ref(self).cast_mut().cast(),
            log,
            register_command: register::register_command,
            register_menu_item: register::register_menu_item,
            unregister,
            storage_dir,
            language,
            show_status,
            subscribe: folders::subscribe,
            register_column: register::register_column,
            register_mark: register::register_mark,
            register_icon: register::register_icon,
            set_folder_data: folders::set_folder_data,
            clear_folder_data: folders::clear_folder_data,
            app_version,
            translate,
            register_button: ui::register_button,
            register_toolbar: ui::register_toolbar,
            register_menu_bar_item: ui::register_menu_bar_item,
            register_status_item: ui::register_status_item,
            set_status_item: ui::set_status_item,
            register_provider: ui::register_provider,
            register_setting: ui::register_setting,
            get_setting: ui::get_setting,
            set_setting: ui::set_setting,
            show_dialog: ui::show_dialog,
            get_list: info::get_list,
            get_windows: info::get_windows,
            get_theme: info::get_theme,
            get_clipboard: info::get_clipboard,
            set_clipboard: actions::set_clipboard,
            navigate: actions::navigate,
            select: select::select,
            refresh: actions::refresh,
            open: actions::open,
            file_operation: ops::file_operation,
            notify: actions::notify,
            progress_start: actions::progress_start,
            progress_update: actions::progress_update,
            progress_end: actions::progress_end,
            progress_cancelled: actions::progress_cancelled,
            plugin_id: places::plugin_id,
            register_sidebar_section: places::register_sidebar_section,
            set_sidebar_entries: places::set_sidebar_entries,
            register_virtual_folder: places::register_virtual_folder,
            get_selection: select::get_selection,
            get_selections: select::get_selections,
            get_commands: info::get_commands,
            get_trash: ops::get_trash,
            cancel_operation: ops::cancel_operation,
            undo: ops::undo,
            redo: ops::redo,
            tab_action: tabs::tab_action,
            window_action: tabs::window_action,
            run_command: general::run_command,
            start_search: general::start_search,
            show_properties: general::show_properties,
            open_with: general::open_with,
            open_terminal: general::open_terminal,
            terminal_send: general::terminal_send,
            set_favorite: general::set_favorite,
            show_preview: general::show_preview,
            dialog_field_error: form::dialog_field_error,
            dialog_state: form::dialog_state,
            secret_set: secrets::secret_set,
            secret_get: secrets::secret_get,
            secret_delete: secrets::secret_delete,
            register_node_type: node::register_node_type,
            register_field: node::register_field,
            register_profile: node::register_profile,
            register_root: node::register_root,
            node_path: node::node_path,
            node_address: node::node_address,
            nodes_changed: node::nodes_changed,
            description_changed: node::description_changed,
            get_held_nodes: node::get_held_nodes,
            answer_nodes: jobs::answer_nodes,
            answer_message: jobs::answer_message,
            answer_description: jobs::answer_description,
            answer_address: jobs::answer_address,
            answer_bytes: jobs::answer_bytes,
            answer_done: jobs::answer_done,
            answer_error: jobs::answer_error,
            job_progress: jobs::job_progress,
            read: stream::read,
            beat,
            answer_image: file_answers::answer_image,
            answer_document: file_answers::answer_document,
            answer_rows: file_answers::answer_rows,
            answer_text: file_answers::answer_text,
            job_start: job_start::job_start,
            job_end: job_start::job_end,
            job_cancel: job_start::job_cancel,
            op_copy: operations::op_copy,
            op_move: operations::op_move,
            op_copy_as: operations::op_copy_as,
            op_rename: operations::op_rename,
            op_trash: operations::op_trash,
            op_delete: operations::op_delete,
            op_compress: operations::op_compress,
            op_extract: operations::op_extract,
            op_new_folder: operations::op_new_folder,
            op_new_file: operations::op_new_file,
            op_link: operations::op_link,
            op_symlink: operations::op_symlink,
            op_restore: operations::op_restore,
            op_empty_trash: operations::op_empty_trash,
            op_set_attributes: operations::op_set_attributes,
            show_form: form::show_form,
            define_setting: form::define_setting,
            tab_activate: tab_calls::tab_activate,
            tab_close: tab_calls::tab_close,
            tab_pin: tab_calls::tab_pin,
            tab_group: tab_calls::tab_group,
            tab_group_new: tab_calls::tab_group_new,
            group_rename: tab_calls::group_rename,
            list_set_view: tab_calls::list_set_view,
            list_set_sort: tab_calls::list_set_sort,
            list_set_grouping: tab_calls::list_set_grouping,
            list_set_filter: tab_calls::list_set_filter,
            select_items: select::select_items,
            select_pattern: select::select_pattern,
            select_all: select::select_all,
            select_none: select::select_none,
            select_invert: select::select_invert,
            set_item_marks: folder_parts::set_item_marks,
            set_item_values: folder_parts::set_item_values,
            set_folder_status: folder_parts::set_folder_status,
            get_node_list: node_list::get_node_list,
            register_file_menu_item: per_place::register_file_menu_item,
            register_folder_menu_item: per_place::register_folder_menu_item,
            register_background_menu_item: per_place::register_background_menu_item,
            register_drive_menu_item: per_place::register_drive_menu_item,
            register_sidebar_menu_item: per_place::register_sidebar_menu_item,
            register_node_menu_item: per_place::register_node_menu_item,
            register_icon_provider: per_place::register_icon_provider,
            register_thumbnail_provider: per_place::register_thumbnail_provider,
            register_preview_provider: per_place::register_preview_provider,
            register_properties_provider: per_place::register_properties_provider,
            register_viewer_provider: per_place::register_viewer_provider,
            set_drive_icon: per_place::set_drive_icon,
            register_node_section: per_place::register_node_section,
            register_menu: level::register_menu,
            register_dropdown_item: level::register_dropdown_item,
            register_surface: surface::register_surface,
            surface_set_value: surface::surface_set_value,
            surface_set_enabled: surface::surface_set_enabled,
            surface_set_error: surface::surface_set_error,
            canvas_present: canvas::canvas_present,
            canvas_transform: canvas::canvas_transform,
            canvas_image: canvas::canvas_image,
        }
    }

    /// Logs on the plugin's behalf (host-side errors about the plugin).
    /// The minor API version the plugin is treated as built for.
    pub fn api_minor(&self) -> u16 {
        self.api_minor
    }

    pub fn log(&self, level: LogLevel, text: String) {
        self.send(FromHost::Log { plugin: self.plugin, level, text });
    }

    /// Whether events of `flag` reach the plugin.
    pub fn subscribed_to(&self, flag: u32) -> bool {
        self.subscribed.load(Ordering::Relaxed) & flag != 0
    }

    pub fn set_theme(&self, theme: Theme) {
        *lock(&self.theme) = theme;
    }

    /// filemar's language changed: reads the plugin's translations for it and sends its contributions again,
    /// translated.
    pub fn set_language(&self, language: &str) {
        self.strings.set_language(language);
        let registry = self.registry();
        for original in registry.originals() {
            self.send(FromHost::Contribute { plugin: self.plugin, contribution: self.strings.translated(original) });
        }
    }

    /// The user cancelled progress card `id`.
    pub fn cancel_progress(&self, id: u64) {
        self.shared.cancel(id);
    }

    /// The user changed setting `id`.
    pub fn set_setting_value(&self, id: String, value: String) {
        lock(&self.settings).insert(id, value);
    }

    /// The plugin is shut down: from now on its calls send nothing (queries fail at once). Waits for a send that
    /// is under way, so nothing of the plugin's follows the host's answer to the unload.
    pub fn close(&self) {
        *self.out.write().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The plugin is not shut down yet.
    fn is_open(&self) -> bool {
        self.out.read().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    /// Sends `message`; false once the plugin is shut down.
    fn send(&self, message: FromHost) -> bool {
        let out = self.out.read().unwrap_or_else(PoisonError::into_inner);
        out.as_ref().is_some_and(|out| out.send(message).is_ok())
    }

    fn act(&self, action: Action) {
        self.send(FromHost::Act { plugin: self.plugin, action });
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        lock(&self.registry)
    }

    /// Records `original` under its id (with the command and toolbar it depends on) and sends it translated; fails
    /// if the id is taken. Sent while holding the lock, so a racing `unregister` cannot overtake it.
    fn contribute(&self, parents: &[&str], original: Contribution) -> Result<(), FmStatus> {
        let mut registry = self.registry();
        if registry.contains(original.id()) {
            return Err(FmStatus::DUPLICATE_ID);
        }
        let contribution = self.strings.translated(&original);
        registry.add(parents, original);
        self.send(FromHost::Contribute { plugin: self.plugin, contribution });
        Ok(())
    }

    /// Asks filemar and waits for its reply as long as it takes – filemar answers every query, late when a list
    /// loads or another plugin has to be asked first – or until the plugin is shut down.
    fn query(&self, request: Query) -> Option<Reply> {
        self.query_unless(request, &|| false)
    }

    /// [`HostContext::query`] that gives up (`None`) once `stop` is true; filemar hears that nobody waits.
    fn query_unless(&self, request: Query, stop: &dyn Fn() -> bool) -> Option<Reply> {
        let query = self.shared.new_id();
        let (tx, rx) = sync_channel(1);
        lock(&self.shared.queries).insert(query, tx);
        let _hosted = self.hosted();
        let mut reply = None;
        if self.send(FromHost::Query { query, plugin: self.plugin, request }) {
            while self.is_open() && reply.is_none() {
                if stop() {
                    self.send(FromHost::QueryDropped { query });
                    break;
                }
                reply = rx.recv_timeout(QUERY_POLL).ok();
            }
        }
        lock(&self.shared.queries).remove(&query);
        reply
    }

    /// For work of the host that may take long (waiting for filemar, the credential store, a file): while the
    /// guard lives, the host answers the heartbeat for the plugin's thread – it is not in the plugin's code.
    fn hosted(&self) -> Option<super::pulse::Hosted<'_>> {
        self.on_plugin_thread().then(|| self.pulse.hosted())
    }

    /// Whether the caller is the thread that runs the plugin's calls.
    fn on_plugin_thread(&self) -> bool {
        std::thread::current().id() == self.thread
    }

    /// [`HostContext::query`] for data: a [`Reply::Status`] is its error (`FAILED` for `OK` without data), no reply
    /// (the plugin is shut down) `FAILED`.
    fn fetch(&self, request: Query) -> Result<Reply, FmStatus> {
        match self.query(request) {
            Some(Reply::Status(code, _)) => Err(if code == 0 { FmStatus::FAILED } else { FmStatus(code) }),
            Some(reply) => Ok(reply),
            None => Err(FmStatus::FAILED),
        }
    }

    /// [`HostContext::query`] for an outcome: the value of a [`Reply::Status`] `OK`, else its status (`FAILED` for
    /// another reply or none).
    fn ask(&self, request: Query) -> Result<u64, FmStatus> {
        match self.query(request) {
            Some(Reply::Status(0, value)) => Ok(value),
            Some(Reply::Status(code, _)) => Err(FmStatus(code)),
            _ => Err(FmStatus::FAILED),
        }
    }
}

fn log_level(level: u32) -> LogLevel {
    match level {
        LOG_ERROR => LogLevel::Error,
        LOG_WARN => LogLevel::Warn,
        LOG_INFO => LogLevel::Info,
        LOG_DEBUG => LogLevel::Debug,
        _ => LogLevel::Info,
    }
}

unsafe extern "C" fn log(host: *mut c_void, level: u32, message: FmStr) {
    // SAFETY: the plugin passes back our pointer and a borrowed string (ABI contract).
    let (ctx, message) = unsafe { (context(host), message.as_str()) };
    ctx.log(log_level(level), message.map_or_else(|_| String::from("(log text is not UTF-8)"), str::to_owned));
}

unsafe extern "C" fn beat(host: *mut c_void) {
    // SAFETY: our pointer (ABI contract). Taking the context is the sign of life.
    let _ = unsafe { context(host) };
}

unsafe extern "C" fn show_status(host: *mut c_void, level: u32, message: FmStr) {
    // SAFETY: as `log`.
    let (ctx, message) = unsafe { (context(host), message.as_str()) };
    let Ok(text) = message else { return };
    let error = matches!(log_level(level), LogLevel::Error | LogLevel::Warn);
    ctx.send(FromHost::Status { plugin: ctx.plugin, error, text: text.to_owned() });
}

unsafe extern "C" fn unregister(host: *mut c_void, id_str: FmStr) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    let (ctx, removed) = match unsafe { (context(host), text(id_str)) } {
        (ctx, Ok(removed)) => (ctx, removed),
        (_, Err(e)) => return e,
    };
    let mut registry = ctx.registry();
    let ids = registry.remove(removed);
    if ids.is_empty() {
        return FmStatus::NOT_FOUND;
    }
    ctx.send(FromHost::Withdraw { plugin: ctx.plugin, ids });
    FmStatus::OK
}

unsafe extern "C" fn storage_dir(host: *mut c_void) -> FmStr {
    // SAFETY: our pointer (ABI contract); the string lives as long as the context.
    FmStr::new(&unsafe { context(host) }.storage_dir)
}

unsafe extern "C" fn language(host: *mut c_void) -> FmStr {
    // SAFETY: our pointer (ABI contract); interned strings live as long as the context.
    unsafe { context(host) }.strings.language()
}

unsafe extern "C" fn app_version(host: *mut c_void) -> FmStr {
    // SAFETY: as `storage_dir`.
    FmStr::new(&unsafe { context(host) }.app_version)
}

unsafe extern "C" fn translate(host: *mut c_void, s: FmStr) -> FmStr {
    // SAFETY: our pointer and a borrowed string (ABI contract); interned strings live as long as the context, an
    // untranslated text is the plugin's own argument (borrowed like it, as the ABI says).
    unsafe {
        let ctx = context(host);
        match s.as_str() {
            Ok(original) => ctx.strings.translate(original).unwrap_or(s),
            Err(_) => FmStr::EMPTY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jobs_cancelled_last_are_remembered() {
        let shared = HostShared::default();
        assert!(!shared.job_cancelled(7));
        shared.cancel_job(7);
        assert!(shared.job_cancelled(7) && !shared.job_cancelled(8));
        assert!(!shared.job_cancelled(0), "0 is no job");
        for job in 100..100 + CANCELLED_JOBS as u64 {
            shared.cancel_job(job);
        }
        assert!(!shared.job_cancelled(7) && shared.job_cancelled(100));
    }
}
