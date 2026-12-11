//! The column view's UI-free model: the folders on the way to the shown folder ([`ColumnChain`]), what a column
//! is for ([`ColumnRole`], [`ColumnId`]), what a column the view reads itself shows ([`SideListing`] by
//! [`ListingRules`], [`SideState`], [`ReadFailure`], [`read_side`]), where the columns lie ([`Strip`]), how wide
//! one is ([`ColumnWidth`]) and how large the rows' icons are ([`IconSize`]), kept in the view's section of the
//! tab's look ([`ColumnsLook`]).

mod chain;
mod listing;
mod look;
mod role;
mod strip;
mod width;

pub(crate) use chain::ColumnChain;
pub(crate) use listing::{ListingRules, ReadFailure, SideListing, SideState, read_side};
pub(crate) use look::{ColumnsLook, IconSize};
pub(crate) use role::{ColumnId, ColumnRole};
pub(crate) use strip::Strip;
pub(crate) use width::ColumnWidth;
