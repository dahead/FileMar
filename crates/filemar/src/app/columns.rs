//! The only list of the details view's columns: their descriptions in the order of menus and settings (within their
//! groups), like the views'. A static because the settings and the command table read them without a context.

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
    &fs::STATUS,
    &fs::COMPARE,
]);

/// The columns of the process.
#[expect(dead_code, reason = "the column descriptions are registered step by step; the list reads them later")]
pub(crate) fn registry() -> &'static ColumnRegistry {
    &COLUMNS
}
