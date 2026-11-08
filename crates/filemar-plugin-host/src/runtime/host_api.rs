//! The host's side of the plugin ABI: the functions behind `FmHostApi`, one [`HostContext`] per plugin.

use crate::protocol::{Contribution, FromHost, LogLevel, PluginKey};
use filemar_plugin_api::abi::{
    self, FmCommand, FmHostApi, FmMenuItem, FmStatus, FmStr, LOG_DEBUG, LOG_ERROR, LOG_INFO, LOG_WARN, MENU_ALL,
};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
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

/// The plugin's registered ids. Commands and menu items share one id space (`unregister` takes any id).
#[derive(Default)]
struct Registry {
    commands: HashSet<String>,
    /// Menu item id → id of the command it runs.
    menu_items: HashMap<String, String>,
}

impl Registry {
    fn contains(&self, id: &str) -> bool {
        self.commands.contains(id) || self.menu_items.contains_key(id)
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
            register_command,
            register_menu_item,
            unregister,
            storage_dir,
            language,
        }
    }

    /// Logs on the plugin's behalf (host-side errors about the plugin).
    pub fn log(&self, level: LogLevel, text: String) {
        let _ = self.out.send(FromHost::Log { plugin: self.plugin, level, text });
    }

    fn contribute(&self, contribution: Contribution) {
        let _ = self.out.send(FromHost::Contribute { plugin: self.plugin, contribution });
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

fn status(result: Result<(), FmStatus>) -> FmStatus {
    result.err().unwrap_or(FmStatus::OK)
}

unsafe extern "C" fn log(host: *mut c_void, level: u32, message: FmStr) {
    // SAFETY: the plugin passes back our pointer and a borrowed string (ABI contract).
    let (ctx, message) = unsafe { (context(host), message.as_str()) };
    let level = match level {
        LOG_ERROR => LogLevel::Error,
        LOG_WARN => LogLevel::Warn,
        LOG_INFO => LogLevel::Info,
        LOG_DEBUG => LogLevel::Debug,
        _ => LogLevel::Info,
    };
    ctx.log(level, message.map_or_else(|_| String::from("(log text is not UTF-8)"), str::to_owned));
}

unsafe extern "C" fn register_command(host: *mut c_void, command: *const FmCommand) -> FmStatus {
    // SAFETY: our pointer and a command valid for the call (ABI contract); `size` is checked before the copy.
    status(unsafe {
        (|| {
            if command.is_null() || (*command).size < size_of::<FmCommand>() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let (ctx, c) = (context(host), *command);
            let contribution = Contribution::Command {
                id: id(c.id)?.to_owned(),
                title: text(c.title)?.to_owned(),
                description: text(c.description)?.to_owned(),
                shortcut: text(c.shortcut)?.to_owned(),
            };
            let mut registry = ctx.registry();
            if registry.contains(contribution.id()) {
                return Err(FmStatus::DUPLICATE_ID);
            }
            registry.commands.insert(contribution.id().to_owned());
            // Sent while holding the lock, so a racing `unregister` cannot overtake it.
            ctx.contribute(contribution);
            Ok(())
        })()
    })
}

unsafe extern "C" fn register_menu_item(host: *mut c_void, item: *const FmMenuItem) -> FmStatus {
    // SAFETY: as `register_command`.
    status(unsafe {
        (|| {
            if item.is_null() || (*item).size < size_of::<FmMenuItem>() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let (ctx, m) = (context(host), *item);
            if m.targets == 0 {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            if m.targets & !MENU_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let item_id = id(m.id)?;
            let command = id(m.command)?;
            let extensions =
                m.extensions.as_slice().iter().map(|&e| text(e).map(str::to_owned)).collect::<Result<_, _>>()?;
            let mut registry = ctx.registry();
            if registry.contains(item_id) {
                return Err(FmStatus::DUPLICATE_ID);
            }
            if !registry.commands.contains(command) {
                return Err(FmStatus::NOT_FOUND);
            }
            registry.menu_items.insert(item_id.to_owned(), command.to_owned());
            ctx.contribute(Contribution::MenuItem {
                id: item_id.to_owned(),
                command: command.to_owned(),
                targets: m.targets,
                extensions,
            });
            Ok(())
        })()
    })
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
    } else if registry.menu_items.remove(removed).is_none() {
        return FmStatus::NOT_FOUND;
    }
    ids.push(removed.to_owned());
    let _ = ctx.out.send(FromHost::Withdraw { plugin: ctx.plugin, ids });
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
