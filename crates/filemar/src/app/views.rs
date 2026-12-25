//! The only list of the views: their registrations in View menu order. A static because the command table and the
//! settings read the modes without a context; being a plain constant, it exists before anything reads it.

use crate::list;
use filemar_view::registry::ViewRegistry;

static VIEWS: ViewRegistry = ViewRegistry::new(&[
    list::view_states::CLASSIC,
    filemar_view_columns::SPEC,
    filemar_view_picture::SPEC,
    filemar_view_video::SPEC,
    filemar_view_audio::SPEC,
    filemar_view_space::SPEC,
    filemar_view_timeline::SPEC,
    filemar_view_calendar::SPEC,
    filemar_view_metro::SPEC,
    filemar_view_scape::SPEC,
    filemar_view_library::SPEC,
    filemar_view_fps::SPEC,
    filemar_view_plat::SPEC,
    filemar_view_office::SPEC,
]);

/// The views of the process.
pub(crate) fn registry() -> &'static ViewRegistry {
    &VIEWS
}
