//! The calendar heatmap, UI-free: when the files below a folder were changed. A worker scan ([`scan`]) reads every
//! file below the folder into one compact [`Table`] (folder index, name in an arena, size, the three dates) and
//! counts the files of each local day for each date ([`days::DayCounts`]), so switching between the date modified,
//! created and accessed needs no new scan. Past [`scan::KEEP`] files the days are still counted but the files no
//! longer kept; the files of a day are then read by a scan of their own ([`scan::scan_range`]). A folder that is not
//! scanned (a server folder, search results) gets a table of the list's items ([`Table::flat`]). A change in the
//! root folder itself is patched in without walking everything again ([`patch`]).

mod days;
mod patch;
mod scan;
mod table;

pub(crate) use days::{
    Day, DaySpan, add_months, cell as day_cell, date as day_date, day_at, month_span, of_date as day_of_date,
    of_time as day_of_time, start as day_start, weeks as weeks_of_year, year as day_year, year_span,
};
pub(crate) use patch::patch_root;
pub(crate) use scan::{scan, scan_range};
pub(crate) use table::{DateKind, Dates, Table};
