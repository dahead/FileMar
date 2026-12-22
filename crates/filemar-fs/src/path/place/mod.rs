//! The place a list or tab shows (not a favorite: favorites are application model, in core's `navigation`): one
//! value per kind of place ([`Place`]), its text form (`Display`/`FromStr`, [`Place::from_path`]), the paths it is
//! made of ([`LocalPath`], [`ArchivePath`], [`RemotePath`]), and where an item lies ([`ItemLocation`]).

mod archive_name;
mod archive_path;
mod item;
mod local;
mod location;
mod remote_url;
mod rules;
mod server;
mod server_name;
mod server_path;
mod text_form;
mod value;

pub use archive_name::{ArchiveFile, ArchiveFormat, FolderFormat, TarCompression};
pub use archive_path::ArchivePath;
pub use item::{ItemKey, ItemPath, NoItemPath};
pub use local::LocalPath;
pub use location::ItemLocation;
pub use remote_url::RemotePath;
pub use rules::{PlaceRules, Rules};
pub use server::{Connector, HostName, Protocol, Scheme, Server, ServerScheme, UserName};
pub use server_name::ServerName;
pub use server_path::ServerPath;
pub use text_form::PlaceError;
pub use value::{ArchiveLocation, ItemAccess, NestedArchive, Place, SearchView};
