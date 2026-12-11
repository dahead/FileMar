//! The column view's UI-free model: how wide a column is ([`ColumnWidth`]) and how large the rows' icons are
//! ([`IconSize`]), kept in the view's section of the tab's look ([`ColumnsLook`]).

mod look;
mod width;

pub(crate) use look::{ColumnsLook, IconSize};
pub(crate) use width::ColumnWidth;
