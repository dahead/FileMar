//! The state every window of the process shares, as GPUI globals with one responsibility each, and the [`startup`]
//! that makes and connects them in one visible order.

pub(crate) mod discovery;
pub(crate) mod lanes;
pub(crate) mod notices;
pub(crate) mod office_store;
pub(crate) mod session_store;
pub(crate) mod settings_store;
pub(crate) mod startup;
pub(crate) mod view_prefs;
