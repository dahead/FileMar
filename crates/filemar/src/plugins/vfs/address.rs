//! Addresses of levels of virtual file systems: what the address bar shows (the plugin's `address`, else the scheme,
//! `://` and the segments joined by the folder's separator) and where typed text goes. filemar checks it in this
//! order: its own names ("This PC", the trash, `::` paths), absolute local paths, registered schemes (the owning
//! plugin resolves the address), and while a level is shown everything else goes unchanged to its plugin with the
//! shown chain as the base (`..`, `.` and `a/b` are the plugin's to read).

use filemar_core::{chain, virtual_folder};
use filemar_plugin_api::abi::{PROVIDE_RESOLVE, PROVIDER_FOLDER};
use filemar_plugin_host::client::{ProvideRequest, Provided, ReadMsg};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The text the address bar shows for the level `path`; `None` when it is no level or its plugin does not run.
pub fn display(path: &Path) -> Option<String> {
    let level = virtual_folder::vfs_level(path)?;
    if let Some(names) = super::titles::get(path.to_str()?).filter(|n| !n.address.is_empty()) {
        return Some(names.address);
    }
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

/// What "Copy path" copies for the entry `id` of the level `level`: its address, the separator and the id.
pub fn entry_address(level: &Path, id: &str) -> Option<String> {
    let mut out = display(level)?;
    let info = super::super::virtual_folders::info(level)?;
    if !out.ends_with(&info.separator) {
        out.push_str(&info.separator);
    }
    out.push_str(id);
    Some(out)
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
    let (_, answers) = client.read(&typed.plugin, request);
    loop {
        let data = match answers.recv_timeout(Duration::from_secs(600)) {
            Ok(ReadMsg::Answer(Some(Provided::Pending))) => continue,
            Ok(ReadMsg::Answer(Some(data)) | ReadMsg::Batch { data, .. }) => data,
            Ok(ReadMsg::Answer(None)) | Err(_) => return Err(failed()),
        };
        return match data {
            Provided::Path(segments) => Ok(PathBuf::from(chain::path(&typed.plugin, &typed.folder, &segments))),
            Provided::Error(text) => Err(text),
            _ => Err(failed()),
        };
    }
}
