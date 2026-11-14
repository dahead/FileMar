//! filemar's side of the plugins' virtual file systems (API 0.9): the levels lists hold ([`held`]), jobs and the
//! reads that lists share ([`jobs`]), the descriptions of levels ([`levels`]) and their profiles ([`profiles`]),
//! the contents of entries ([`stream`]) and filemar's copies of fetched entries ([`cache`]).

pub mod address;
pub mod cache;
pub mod held;
pub mod jobs;
pub mod levels;
pub mod profiles;
pub mod stream;

pub use held::{Hold, held};
