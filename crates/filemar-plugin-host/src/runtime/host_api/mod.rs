//! The host's side of the plugin ABI: the functions behind `FmHostApi`, one [`HostContext`] per plugin. Registering
//! contributions is [`register`], events and folder data [`folders`].

mod folders;
mod register;

use crate::protocol::{FromHost, LogLevel, PluginKey};
use filemar_plugin_api::abi::{self, FmHostApi, FmStatus, FmStr, LOG_DEBUG, LOG_ERROR, LOG_INFO, LOG_WARN};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::sync::mpsc::Sender;
use std::sync::{Mutex, PoisonError};

/// What the host knows about one loaded plugin; `FmHostApi::host` points to it.
pub struct HostContext {
    plugin: PluginKey,
    storage_dir: String,
    language: String,
    out: Sender<FromHost>,
    registry: Mutex<Registry>,
}

/// The plugin's registered ids. All contributions share one id space (`unregister` takes any id).
#[derive(Default)]
struct Registry {
    commands: HashSet<String>,
    /// Menu item id → id of the command it runs.
    menu_items: HashMap<String, String>,
    columns: HashSet<String>,
    /// Marks and icons: nothing depends on them.
    others: HashSet<String>,
}

impl Registry {
    fn contains(&self, id: &str) -> bool {
        self.commands.contains(id)
            || self.menu_items.contains_key(id)
            || self.columns.contains(id)
            || self.others.contains(id)
    }
}

impl HostContext {
    pub fn new(plugin: PluginKey, storage_dir: String, language: String, out: Sender<FromHost>) -> HostContext {
        HostContext { plugin, storage_dir, language, out, registry: Mutex::default() }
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
        }
    }

    /// Logs on the plugin's behalf (host-side errors about the plugin).
    pub fn log(&self, level: LogLevel, text: String) {
        self.send(FromHost::Log { plugin: self.plugin, level, text });
    }

    fn send(&self, message: FromHost) {
        let _ = self.out.send(message);
    }

    fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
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

/// Copies a struct the plugin passed by pointer. Its `size` (the first field) must be at least `min` (the size of
/// the oldest API version that has the struct); fields a plugin built for an older minor version does not know are
/// zero.
///
/// # Safety
/// `ptr` must be null or point to `size` readable bytes starting with a `usize` size; every field of `T` at or after
/// offset `min` must be valid when zeroed (numbers, `FmStr`, `Option<fn>`).
pub(super) unsafe fn read_sized<T: Copy>(ptr: *const T, min: usize) -> Result<T, FmStatus> {
    if ptr.is_null() {
        return Err(FmStatus::INVALID_ARGUMENT);
    }
    // SAFETY: the caller guarantees a leading `usize` and `size` readable bytes.
    unsafe {
        let size = ptr.cast::<usize>().read_unaligned();
        if size < min {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        let mut out = MaybeUninit::<T>::zeroed();
        std::ptr::copy_nonoverlapping(ptr.cast::<u8>(), out.as_mut_ptr().cast::<u8>(), size.min(size_of::<T>()));
        Ok(out.assume_init())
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
    let mut ids = Vec::new();
    if registry.commands.remove(removed) {
        registry.menu_items.retain(|item, command| {
            let keep = command != removed;
            if !keep {
                ids.push(item.clone());
            }
            keep
        });
    } else if registry.menu_items.remove(removed).is_none()
        && !registry.columns.remove(removed)
        && !registry.others.remove(removed)
    {
        return FmStatus::NOT_FOUND;
    }
    ids.push(removed.to_owned());
    ctx.send(FromHost::Withdraw { plugin: ctx.plugin, ids });
    FmStatus::OK
}

unsafe extern "C" fn storage_dir(host: *mut c_void) -> FmStr {
    // SAFETY: our pointer (ABI contract); the string lives as long as the context.
    FmStr::new(&unsafe { context(host) }.storage_dir)
}

unsafe extern "C" fn language(host: *mut c_void) -> FmStr {
    // SAFETY: as `storage_dir`.
    FmStr::new(&unsafe { context(host) }.language)
}
