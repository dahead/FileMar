//! The search box of a list and what it finds: in the scope "This folder" its text filters the shown items per
//! keystroke, the quick filter chips narrow them further; in the other scopes a search below the folder (by name or
//! by content) replaces the items with its hits, streamed from a worker. A saved search's view shows such hits, and
//! the box only filters them there. [`Finding`] holds the box, its delay, the results and the saved search's scope;
//! the list's methods that also change the items, the selection and the views are in the files beside it. The last
//! finished search the list left stays with its hits, so the tab's history can show it again ([`LeftSearch`]).

mod filtering;
mod left;
mod results;
mod saved_view;
mod scope;
mod search;
mod search_live;
mod search_worker;
mod state;

pub(in crate::list) use left::LeftSearch;
pub(in crate::list) use results::Results;
pub(crate) use scope::Scope;
pub(crate) use search::SearchKind;
pub(crate) use state::FindState;
pub(in crate::list) use state::Finding;
