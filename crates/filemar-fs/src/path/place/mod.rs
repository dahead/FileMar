//! The place a list or tab shows (not a favorite: favorites are application model, in core's `navigation`): one
//! value per kind of place ([`Place`]), its text form (`Display`/`FromStr`, [`Place::from_path`]), and the paths it is
//! made of ([`LocalPath`], [`ArchivePath`], [`RemotePath`]). The code that still passes places as paths keeps a
//! [`PlaceText`] (the text with the place it names) and asks a [`PlaceKind`].

mod archive_name;
mod archive_path;
mod item;
mod kind;
mod local;
mod place_text;
mod remote_url;
mod rules;
mod server;
mod server_name;
mod server_path;
mod text_form;
mod value;

pub use archive_name::ArchiveFormat;
pub use archive_path::ArchivePath;
pub use item::{ItemPath, NoItemPath};
pub use kind::PlaceKind;
pub use local::LocalPath;
pub use place_text::PlaceText;
pub use remote_url::RemotePath;
pub use rules::{PlaceRules, Rules};
pub use server::{HostName, Protocol, Scheme, Server, ServerScheme, UserName};
pub use server_name::ServerName;
pub use server_path::ServerPath;
pub use text_form::PlaceError;
pub use value::{ArchiveLocation, Place};
