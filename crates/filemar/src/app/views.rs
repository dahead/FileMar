//! The only list of the views: their registrations in View menu order, installed once at the start.

use crate::list;
use filemar_view::registry::ViewRegistry;

static VIEWS: ViewRegistry = ViewRegistry::new(&[
    list::view_states::CLASSIC,
    filemar_view_space::SPEC,
    filemar_view_timeline::SPEC,
    filemar_view_calendar::SPEC,
    filemar_view_metro::SPEC,
    filemar_view_scape::SPEC,
    filemar_view_library::SPEC,
    filemar_view_fps::SPEC,
    filemar_view_plat::SPEC,
]);

/// Installs the views of the process (before the command table, the settings or a list read them).
pub(crate) fn install() {
    filemar_view::registry::install(&VIEWS);
}
