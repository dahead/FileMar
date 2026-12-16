//! The column view's UI-free model: the folders on the way to the shown folder ([`ColumnChain`]), what a column
//! is for ([`ColumnRole`], [`ColumnId`]), what a column the view reads itself shows ([`SideListing`] by
//! [`ListingRules`], [`SideState`], [`ReadFailure`], [`read_side`], the last ones kept in a [`ListingCache`]; its
//! groups of "Group by" by [`SideGrouping`], [`CollapsedGroups`] and the rows it shows, [`SideRows`]), where the columns lie and what lies under a
//! point ([`Strip`], [`StripHit`], [`SideSpot`]), how wide a column is ([`ColumnWidth`], for single folders [`FolderWidths`]), how large the rows' icons are
//! ([`IconSize`]), kept in the view's section of the tab's look ([`ColumnsLook`]), and the view's section of the
//! settings ([`ColumnsSection`]) with the click that changes the folder ([`SideClick`]), and what a side column marks
//! on its items: favorites and tags ([`ItemMarks`]).

mod cache;
mod chain;
mod click;
mod groups;
mod listing;
mod look;
mod marks;
mod role;
mod strip;
mod width;

pub(crate) use cache::ListingCache;
pub(crate) use chain::ColumnChain;
pub(crate) use click::{ColumnsSection, SideClick};
pub(crate) use groups::{CollapsedGroups, SideGrouping, SideRows};
pub(crate) use listing::{ListingRules, ReadFailure, SideListing, SideState, read_side};
pub(crate) use look::{ColumnsLook, IconSize};
pub(crate) use marks::ItemMarks;
pub(crate) use role::{ColumnId, ColumnRole};
pub(crate) use strip::{SideSpot, Strip, StripHit};
pub(crate) use width::{ColumnWidth, FolderWidths};
