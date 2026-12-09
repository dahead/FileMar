//! The only list of the details view's columns: their descriptions in the order of menus and settings (within their
//! groups), like the views'. A static because the settings and the command table read them without a context.

use crate::list::app_columns as app;
use filemar_view::columns::{self as fs, ColumnRegistry};

static COLUMNS: ColumnRegistry = ColumnRegistry::new(&[
    &fs::NAME,
    &fs::TYPE,
    &fs::SIZE,
    &fs::ATTRIBUTES,
    &fs::TAGS,
    &fs::MODIFIED,
    &fs::CREATED,
    &fs::ACCESSED,
    &fs::CHANGED,
    &app::DIMENSIONS,
    &app::DURATION,
    &fs::STATUS,
    &fs::COMPARE,
    &app::MATCH,
    &app::FOLDER,
    &app::HASH,
    &app::CHECKSUM,
]);

/// The columns of the process.
pub(crate) fn registry() -> &'static ColumnRegistry {
    &COLUMNS
}
