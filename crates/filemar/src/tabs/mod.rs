//! The tabs of a window: each tab has its folder, its back/forward history, an optional group and – once it was
//! shown – its own `FileList` (the per-tab cache: switching tabs shows the list at once). Tabs restored from the
//! session read their folder only when they are first shown.
//!
//! [`Tabs`] coordinates one window's parts: the order with the active tab and the groups ([`TabStrip`]; group use
//! cases in [`Grouping`], where groups stand in [`GroupPlaces`]), the split views ([`SplitViews`]), the closed tabs
//! and the tab bar ([`TabBar`]: layout, animation, drag). A group outlives its tabs: without tabs it stays
//! (settings, session, "Add tab to group") but has no chip in the tab bar. What a tab is – folder, jobs view or
//! shells – is its [`TabKind`]. The bar's elements are in [`paint`] (the
//! window wires them up), conversion to and from the session in [`session`].

pub(crate) mod bar;
pub(crate) mod bar_layout;
mod closed;
mod content;
pub(crate) mod drag;
pub(crate) mod geometry;
mod group;
pub(crate) mod group_name;
mod grouping;
mod groups;
mod kind;
pub(crate) mod list_menu;
pub(crate) mod menu;
mod motion;
mod open_tab;
mod order;
pub(crate) mod paint;
mod places;
mod records;
pub(crate) mod session;
mod split;
mod strip;
mod tab;
pub(crate) mod title;
mod window_tabs;

pub(crate) use group::{GroupName, name_text as group_name_text};
pub(crate) use grouping::GroupTarget;
pub(crate) use kind::TabKind;
pub(crate) use open_tab::OpenTab;
pub(crate) use split::{Half, SplitPair};
pub(crate) use tab::{Tab, TabId, TabScope};
pub(crate) use window_tabs::Tabs;
