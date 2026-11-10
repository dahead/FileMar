//! The host's side of the plugin ABI: the functions behind `FmHostApi`, one [`HostContext`] per plugin.
//! Registering contributions is [`register`] and [`ui`] (ids in [`registry`]), events and folder data [`folders`],
//! translations [`strings`], information [`info`], actions [`actions`], navigation pane sections and virtual folders
//! [`places`].

mod actions;
mod folders;
mod info;
mod pending;
mod places;
mod register;
mod registry;
mod strings;
mod ui;

pub use registry::Registry;

use crate::protocol::{Action, Contribution, FromHost, LogLevel, PluginKey, Query, QueryId, Reply, Theme};
use filemar_plugin_api::abi::{
    self, FmHostApi, FmStatus, FmStr, LOG_DEBUG, LOG_ERROR, LOG_INFO, LOG_WARN, QUERY_TIMEOUT_MS,
};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, SyncSender, sync_channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use strings::Strings;

/// What every plugin of the host shares: queries waiting for filemar's reply, the next id for queries, dialogs,
/// operations and progress cards, and the progress cards the user cancelled.
#[derive(Default)]
pub struct HostShared {
    queries: Mutex<HashMap<QueryId, SyncSender<Reply>>>,
    next_id: AtomicU64,
    cancelled: Mutex<HashSet<u64>>,
}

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
}

/// What the host knows about one loaded plugin; `FmHostApi::host` points to it.
pub struct HostContext {
    plugin: PluginKey,
    /// The manifest's id.
    id: String,
    storage_dir: String,
    app_version: String,
    out: Sender<FromHost>,
    registry: Mutex<Registry>,
    strings: Strings,
    theme: Mutex<Theme>,
    /// Setting id → value the user (or the plugin) set.
    settings: Mutex<HashMap<String, String>>,
    /// `EVENT_*` flags the plugin subscribed to.
    subscribed: AtomicU32,
    shared: std::sync::Arc<HostShared>,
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
            out,
            registry: Mutex::default(),
            strings: Strings::new(spec.plugin_dir, &spec.language),
            theme: Mutex::new(spec.theme),
            settings: Mutex::new(spec.settings.into_iter().collect()),
            subscribed: AtomicU32::new(0),
            shared,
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
            select: pending::select,
            refresh: actions::refresh,
            open: actions::open,
            file_operation: actions::file_operation,
            notify: actions::notify,
            progress_start: actions::progress_start,
            progress_update: actions::progress_update,
            progress_end: actions::progress_end,
            progress_cancelled: actions::progress_cancelled,
            plugin_id: places::plugin_id,
            register_sidebar_section: places::register_sidebar_section,
            set_sidebar_entries: places::set_sidebar_entries,
            register_virtual_folder: places::register_virtual_folder,
            get_selection: pending::get_selection,
            get_selections: pending::get_selections,
            get_commands: pending::get_commands,
            get_trash: pending::get_trash,
            cancel_operation: pending::cancel_operation,
            undo: pending::undo_redo,
            redo: pending::undo_redo,
            tab_action: pending::tab_action,
            window_action: pending::window_action,
            run_command: pending::run_command,
            start_search: pending::start_search,
            show_properties: pending::show_properties,
            open_with: pending::path_only,
            open_terminal: pending::path_and_place,
            terminal_send: pending::terminal_send,
            set_favorite: pending::set_favorite,
            show_preview: pending::path_and_place,
        }
    }

    /// Logs on the plugin's behalf (host-side errors about the plugin).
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

    fn send(&self, message: FromHost) {
        let _ = self.out.send(message);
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

    /// Asks filemar and waits for its reply (at most [`QUERY_TIMEOUT_MS`]).
    fn query(&self, request: Query) -> Option<Reply> {
        let query = self.shared.new_id();
        let (tx, rx) = sync_channel(1);
        lock(&self.shared.queries).insert(query, tx);
        self.send(FromHost::Query { query, plugin: self.plugin, request });
        let reply = rx.recv_timeout(Duration::from_millis(u64::from(QUERY_TIMEOUT_MS))).ok();
        lock(&self.shared.queries).remove(&query);
        reply
    }
}

/// # Safety
/// `host` must be a pointer from [`HostContext::table`] whose context is alive.
unsafe fn context<'a>(host: *mut c_void) -> &'a HostContext {
    // SAFETY: guaranteed by the caller; the context lives until after the plugin's `shutdown`.
    unsafe { &*host.cast::<HostContext>() }
}

/// # Safety
/// As [`FmStr::as_str`].
unsafe fn text<'a>(s: FmStr) -> Result<&'a str, FmStatus> {
    // SAFETY: forwarded.
    unsafe { s.as_str() }.map_err(|_| FmStatus::INVALID_ARGUMENT)
}

/// # Safety
/// As [`FmStr::as_str`]; the id must also be valid ([`crate::valid_id`]).
unsafe fn id<'a>(s: FmStr) -> Result<&'a str, FmStatus> {
    // SAFETY: forwarded.
    let id = unsafe { text(s) }?;
    if crate::valid_id(id) { Ok(id) } else { Err(FmStatus::INVALID_ARGUMENT) }
}

/// # Safety
/// As [`FmStr::as_str`]; empty or a valid id.
unsafe fn optional_id<'a>(s: FmStr) -> Result<&'a str, FmStatus> {
    // SAFETY: forwarded.
    let id = unsafe { text(s) }?;
    if id.is_empty() || crate::valid_id(id) { Ok(id) } else { Err(FmStatus::INVALID_ARGUMENT) }
}

/// # Safety
/// As [`filemar_plugin_api::abi::FmStrList::as_slice`] with strings as [`FmStr::as_str`].
unsafe fn texts(list: filemar_plugin_api::abi::FmStrList) -> Result<Vec<String>, FmStatus> {
    // SAFETY: forwarded.
    unsafe { list.as_slice().iter().map(|&s| text(s).map(str::to_owned)).collect() }
}

/// Copies a struct the plugin passed by pointer; its `size` (the first field) must cover the whole struct.
///
/// # Safety
/// `ptr` must be null or point to `size` readable bytes starting with a `usize` size.
pub(super) unsafe fn read<T: Copy>(ptr: *const T) -> Result<T, FmStatus> {
    if ptr.is_null() {
        return Err(FmStatus::INVALID_ARGUMENT);
    }
    // SAFETY: the caller guarantees a leading `usize`; the whole `T` is read only when `size` covers it.
    unsafe {
        if ptr.cast::<usize>().read_unaligned() < size_of::<T>() {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        Ok(ptr.read_unaligned())
    }
}

fn status(result: Result<(), FmStatus>) -> FmStatus {
    result.err().unwrap_or(FmStatus::OK)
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
    // SAFETY: our pointer and a borrowed string (ABI contract); interned strings live as long as the context.
    unsafe {
        let ctx = context(host);
        match s.as_str() {
            Ok(original) => ctx.strings.translate(original),
            Err(_) => FmStr::EMPTY,
        }
    }
}
