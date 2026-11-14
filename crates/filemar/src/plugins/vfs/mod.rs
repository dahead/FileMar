//! filemar's side of the plugins' virtual file systems (API 0.9): the levels lists hold ([`held`]), reads that lists
//! share ([`reads`]) and the names of levels ([`titles`]).

pub mod address;
pub mod held;
pub mod reads;
pub mod titles;

pub use held::{Hold, held};
