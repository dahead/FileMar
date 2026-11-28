//! Sessions between two windows: a tab moving to another window parks its running shells here, and the window that
//! receives it takes them back by id, so the shells keep running.

use super::session::TermSession;
use gpui::{App, Entity, Global};

/// Sessions between two windows (a tab is being moved).
#[derive(Default)]
struct Parked(Vec<Entity<TermSession>>);

impl Global for Parked {}

/// Keeps `session` running while its tab moves to another window; returns the key to pick it up with (never 0).
pub(super) fn park(session: Entity<TermSession>, cx: &mut App) -> u64 {
    let id = session.read(cx).id();
    cx.default_global::<Parked>().0.push(session);
    id
}

/// Ends the parked shells of `tabs`, which leave for another process: it cannot take a running shell over and
/// starts its own (a parked id does not survive serialization), so these would run on unseen until exit.
pub(crate) fn end_parked(tabs: &[filemar_core::session::TabState], cx: &mut App) {
    for live in tabs.iter().flat_map(|t| &t.terminals).map(|t| t.live).filter(|&l| l != 0) {
        drop(unpark(live, cx));
    }
}

/// Takes a parked session back (in the window that received its tab).
pub(super) fn unpark(id: u64, cx: &mut App) -> Option<Entity<TermSession>> {
    let i = cx.try_global::<Parked>()?.0.iter().position(|s| s.read(cx).id() == id)?;
    Some(cx.global_mut::<Parked>().0.swap_remove(i))
}
