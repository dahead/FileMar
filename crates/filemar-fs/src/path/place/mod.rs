//! The place a list or tab shows (not a favorite: favorites are application model, in core's `navigation`): its
//! path as text, as it travels through filemar (tabs, history, session, address bar), and its kind, parsed once
//! from that text. Code asks the kind what it may do with the place instead of looking at the text. The text stays
//! exactly as it came (a server's subfolder joined on Windows keeps its `\`), so [`Place::path`] gives back what was
//! parsed.

mod archive_name;
mod archive_path;
mod item;
mod kind;
mod local;
mod remote_url;
mod rules;
mod server;
mod server_path;
mod text;
pub use archive_name::ArchiveFormat;
pub use archive_path::ArchivePath;
pub use item::ItemPath;
pub use kind::PlaceKind;
pub use local::LocalPath;
pub use remote_url::{RemotePath, is_remote};
pub use server::{HostName, Protocol, Scheme, Server, ServerScheme, UserName};
pub use server_path::ServerPath;
mod parsed;

pub use parsed::Place;
pub use rules::{PlaceRules, Rules};
