//! Showing the list's folder: navigation, reading and re-reading it, the cache of recently shown folders and the
//! memory budget of the listings nobody sees. [`Browsing`] holds the state; the list's operations that also change
//! its items, selection and views are in `nav.rs` (navigation, refresh, watcher changes), `read.rs` (a read's
//! batches and its end) and `budget.rs` (dropping and reading again what nobody sees).

pub(crate) mod budget;
mod nav;
mod read;
mod state;

pub(in crate::list) use state::Browsing;
