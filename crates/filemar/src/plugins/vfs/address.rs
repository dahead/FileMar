//! Addresses of levels and entries of virtual file systems: what the address bar shows and "Copy path" copies (the
//! plugin's `address` of the chain, else the scheme, `://` and the segments joined by the folder's separator) and
//! where typed text goes. filemar checks it in this
//! order: its own names ("This PC", the trash, `::` paths), absolute local paths, registered schemes (the owning
//! plugin resolves the address), and while a level is shown everything else goes unchanged to its plugin with the
//! shown chain as the base (`..`, `.` and `a/b` are the plugin's to read).

use filemar_core::{chain, virtual_folder};
use filemar_plugin_api::abi::{PROVIDE_LEVEL, PROVIDE_RESOLVE, PROVIDER_FOLDER};
use filemar_plugin_host::client::{Level, ProvideRequest, Provided};
use std::path::{Path, PathBuf};

/// The scheme, `://` and the segments of `path` joined by its folder's separator.
fn joined(path: &Path) -> Option<String> {
    let level = virtual_folder::vfs_level(path)?;
    let info = super::super::virtual_folders::info(path)?;
    let mut out = format!("{}://", info.scheme);
    for (i, segment) in chain::segments(level.argument).enumerate() {
        if i > 0 {
            out.push_str(&info.separator);
        }
        out.push_str(&segment);
    }
    Some(out)
}

/// The text the address bar shows for the level `path`; `None` when it is no level or its plugin does not run.
pub fn display(path: &Path) -> Option<String> {
    virtual_folder::vfs_level(path)?;
    let described = super::levels::get(path.to_str()?).map(|d| d.address).filter(|a| !a.is_empty());
    described.or_else(|| joined(path))
}

/// Asks the plugin for the description of the chain `path` names (a level or an entry). `Ok(None)`: the plugin
/// answered nothing (every field at its default); `Err`: why it failed, for the user (empty: `stop` became true).
/// Blocks until the plugin answered: call it from a worker.
pub fn describe(path: &Path, stop: &dyn Fn() -> bool) -> Result<Option<Level>, String> {
    let (Some(level), Some(text)) = (virtual_folder::vfs_level(path), path.to_str()) else {
        return Err(String::new());
    };
    let not_running =
        || filemar_core::tf!("This folder belongs to the plugin “{}”, which is not running.", level.plugin);
    let client = super::super::providers::client().ok_or_else(not_running)?;
    let request = ProvideRequest {
        provider: level.folder.to_owned(),
        kind: PROVIDER_FOLDER,
        path: text.to_owned(),
        segments: chain::segment_list(level.argument),
        reason: PROVIDE_LEVEL,
        ..ProvideRequest::default()
    };
    match super::jobs::ask(&client, level.plugin, request, stop) {
        Ok(Some(Provided::Level(described))) => Ok(Some(*described)),
        Ok(None) => Ok(None),
        Ok(Some(Provided::Error(text))) => Err(text),
        Ok(Some(_)) => Err(filemar_core::tf!("The plugin “{}” did not describe this folder.", level.plugin)),
        Err(()) if stop() => Err(String::new()),
        Err(()) => Err(not_running()),
    }
}

/// What "Copy path" copies for the entry `path`: the address its plugin gives its chain, else the scheme, `://`
/// and its segments joined by the separator. Blocks like [`describe`]: call it from a worker.
pub fn entry_text(path: &Path) -> Option<String> {
    let described = describe(path, &|| false).ok().flatten().map(|l| l.address).filter(|a| !a.is_empty());
    described.or_else(|| joined(path))
}

/// A typed address that a plugin resolves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToPlugin {
    pub plugin: String,
    pub folder: String,
    /// The level the text is relative to (empty for an address with the scheme).
    pub base: Vec<String>,
    pub text: String,
}

/// Where typed `text` goes while `shown` is shown: `None` for filemar (its own names and absolute local paths).
pub fn route(text: &str, shown: &Path) -> Option<ToPlugin> {
    let typed = text.trim();
    let own = typed.starts_with("::")
        || typed.eq_ignore_ascii_case("This PC")
        || typed.to_lowercase() == filemar_core::i18n::t("This PC").to_lowercase()
        || Path::new(typed).is_absolute();
    if own {
        return None;
    }
    if let Some((scheme, _)) = typed.split_once("://")
        && let Some((plugin, folder)) = super::super::virtual_folders::by_scheme(&scheme.to_ascii_lowercase())
    {
        return Some(ToPlugin { plugin, folder, base: Vec::new(), text: text.to_owned() });
    }
    let level = virtual_folder::vfs_level(shown)?;
    Some(ToPlugin {
        plugin: level.plugin.to_owned(),
        folder: level.folder.to_owned(),
        base: chain::segment_list(level.argument),
        text: text.to_owned(),
    })
}

/// Asks the plugin for the chain `typed` names and returns the level's path, or the message for the user. Blocks
/// until the plugin answered (a pending answer may take as long as the plugin needs, e.g. a password form): call it
/// from a worker.
pub fn resolve(typed: &ToPlugin) -> Result<PathBuf, String> {
    let failed = || filemar_core::tf!("The plugin “{}” could not open this address.", typed.plugin);
    let client = super::super::providers::client()
        .ok_or_else(|| filemar_core::tf!("The plugin “{}” is not running.", typed.plugin))?;
    let request = ProvideRequest {
        provider: typed.folder.clone(),
        kind: PROVIDER_FOLDER,
        path: chain::path(&typed.plugin, &typed.folder, &typed.base),
        segments: typed.base.clone(),
        reason: PROVIDE_RESOLVE,
        text: typed.text.clone(),
        ..ProvideRequest::default()
    };
    match super::jobs::ask(&client, &typed.plugin, request, &|| false) {
        Ok(Some(Provided::Path(segments))) => Ok(PathBuf::from(chain::path(&typed.plugin, &typed.folder, &segments))),
        Ok(Some(Provided::Error(text))) => Err(text),
        _ => Err(failed()),
    }
}
