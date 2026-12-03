//! Embedded shells. A [`TermSession`] (a GPUI entity) joins a [`shell::Shell`] – the process, its emulator
//! ([`filemar_term::Term`]) and the threads that connect them (`io`) – with a [`view::TermView`], what its view
//! shows and how keys and the pointer move it (`input` maps GPUI's keys and buttons). `element` paints a session,
//! `rows` shapes its rows, `ime` takes typed and composed text, [`area`] is the terminal area of a tab (session strip
//! and view), [`tab`] the terminals a tab owns.
//!
//! A session starts its shell only when it is first shown (restored sessions cost nothing until then). Sessions
//! moving to another window are parked between the windows (`parked`) so the shells keep running.

pub(crate) mod area;
mod colors;
mod element;
mod ime;
pub(crate) mod input;
mod io;
mod parked;
mod rows;
mod session;
pub(crate) mod shell;
pub(crate) mod tab;
pub(crate) mod view;

pub(crate) use parked::end_parked;
pub(crate) use session::{TermEvent, TermSession, TermSessionId};
pub(crate) use shell::home_folder;
