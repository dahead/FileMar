//! The calendar heatmap, UI-free: when the files below a folder were changed. A worker scan ([`scan`]) reads every
//! file below the folder into one compact [`Table`] (folder, name in an arena, size, the three dates) and counts the
//! files of each local day for each date ([`counts::DayCounts`]), so switching between the date modified, created
//! and accessed needs no new scan. Past [`scan::KEEP`] files the days are still counted but the files no longer
//! kept; the files of a day are then read by a scan of their own ([`scan::scan_range`]). A folder that is not
//! scanned (a server folder, search results) gets a table of the list's items ([`Table::flat`]). A change in the
//! root folder itself is patched in without walking everything again ([`patch`]).

mod counts;
mod day_cache;
mod patch;
mod scan;
mod table;
mod year_grid;

pub(crate) use counts::HeatLevel;
pub(crate) use patch::{RootItem, patch_root};
pub(crate) use scan::{scan, scan_range};
pub(crate) use table::{Dates, FileId, FlatFile, Table};
pub(crate) use year_grid::{CellPos, YearGrid};
