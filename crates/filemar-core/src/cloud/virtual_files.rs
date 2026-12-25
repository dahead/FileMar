//! Virtual files of the sync clients that keep them without the system's help: how a synced folder has its files that
//! are only online ([`VirtualFiles`]), and how such a file is told from one whose content is here, by its name
//! ([`mark_placeholder`]) or by the attribute OpenVFS keeps on it ([`open_vfs_state`]). No I/O: the platform layer
//! reads the attribute.

use filemar_fs::listing::{CloudState, ItemKind, ItemMeta};
use serde::Deserialize;

/// How a Nextcloud-like client keeps the files of a synced folder that are only online.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VirtualFiles {
    /// It has none: every file is on the disk.
    #[default]
    Off,
    /// As tiny files with the client's own ending ([`mark_placeholder`]).
    Suffix,
    /// As empty files with an attribute that names the program to open them with (an experiment of Nextcloud's that
    /// it prefers every other way to; filemar does not read it).
    HydrateExec,
    /// With OpenVFS, a file system of its own over the folder (Linux; Nextcloud and OpenCloud).
    OpenVfs,
    /// With Windows' Cloud Files API.
    CloudFiles,
}

impl VirtualFiles {
    /// The way the client's configuration calls `mode` (`virtualFilesMode`); one filemar does not know counts as off.
    pub(super) fn from_config(mode: &str) -> VirtualFiles {
        match mode {
            "suffix" => VirtualFiles::Suffix,
            "xattr" => VirtualFiles::HydrateExec,
            "openvfs" => VirtualFiles::OpenVfs,
            "wincfapi" => VirtualFiles::CloudFiles,
            _ => VirtualFiles::Off,
        }
    }

    /// A listing of the folder knows which files are only online.
    pub fn tells_state(self) -> bool {
        match self {
            VirtualFiles::Suffix | VirtualFiles::OpenVfs | VirtualFiles::CloudFiles => true,
            VirtualFiles::Off | VirtualFiles::HydrateExec => false,
        }
    }
}

/// The endings of Nextcloud's and ownCloud's placeholders.
const PLACEHOLDER_ENDINGS: [&[u8]; 2] = [b".nextcloud", b".owncloud"];
/// The size of such a placeholder: the client writes a single space.
const PLACEHOLDER_SIZE: u64 = 1;

/// Marks the item `name` as only online if it is the placeholder of a client with [`VirtualFiles::Suffix`].
pub fn mark_placeholder(name: &[u8], meta: &mut ItemMeta) {
    if meta.kind == ItemKind::File
        && meta.size == PLACEHOLDER_SIZE
        && PLACEHOLDER_ENDINGS.iter().any(|ending| name.ends_with(ending))
    {
        meta.attrs = meta.attrs.with_cloud_state(CloudState::OnlineOnly);
    }
}

/// The attribute OpenVFS keeps on every file and folder it synced (its mounted file system answers it for all).
pub const OPEN_VFS_DATA: &str = "user.openvfs.data";
/// The attribute on the synced folder itself, there also while the client does not run.
pub const OPEN_VFS_REGISTRATION: &str = "user.openvfs.registration";

/// What filemar reads of the value of [`OPEN_VFS_DATA`], a MessagePack map.
#[derive(Deserialize)]
struct OpenVfsData {
    state: Hydration,
    pinstate: Pin,
}

/// Whether a file's content is here, as OpenVFS numbers it.
#[derive(Clone, Copy, Deserialize)]
#[serde(try_from = "u8")]
enum Hydration {
    Hydrated,
    Dehydrated,
    /// Its download runs.
    Hydrating,
}

impl TryFrom<u8> for Hydration {
    type Error = &'static str;

    fn try_from(number: u8) -> Result<Hydration, &'static str> {
        match number {
            0 => Ok(Hydration::Hydrated),
            1 => Ok(Hydration::Dehydrated),
            2 => Ok(Hydration::Hydrating),
            _ => Err("unknown state"),
        }
    }
}

/// What the user wants for a file, as far as it matters here.
#[derive(Clone, Copy, Deserialize)]
#[serde(from = "u8")]
enum Pin {
    /// "Always available locally".
    AlwaysLocal,
    /// Everything else: not set, taken from the folder, online only, not synced.
    NotKept,
}

impl From<u8> for Pin {
    fn from(number: u8) -> Pin {
        const ALWAYS_LOCAL: u8 = 2;
        if number == ALWAYS_LOCAL { Pin::AlwaysLocal } else { Pin::NotKept }
    }
}

/// The state in `data`, the value of [`OPEN_VFS_DATA`]; `None` if it is not one filemar can read.
pub fn open_vfs_state(data: &[u8]) -> Option<CloudState> {
    let data: OpenVfsData = rmp_serde::from_slice(data).ok()?;
    Some(match (data.state, data.pinstate) {
        (Hydration::Dehydrated | Hydration::Hydrating, _) => CloudState::OnlineOnly,
        (Hydration::Hydrated, Pin::AlwaysLocal) => CloudState::Pinned,
        (Hydration::Hydrated, Pin::NotKept) => CloudState::Local,
    })
}
