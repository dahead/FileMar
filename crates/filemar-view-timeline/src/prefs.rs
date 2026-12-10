//! What the view keeps of the settings ([`Prefs`]): read when the settings are new to the view, so painting and
//! input derive nothing from them.

use crate::TimelinePrefs;
use filemar_view::view_cx::ViewMut;
use gpui::App;
use std::sync::Arc;

/// The settings as the view reads them while painting and taking input.
#[derive(Clone, Default)]
pub(crate) struct Prefs {
    /// The view's own preferences: its section of the settings.
    pub(crate) own: Arc<TimelinePrefs>,
    /// How much the view animates.
    pub(crate) motion: filemar_ui_base::anim::Motion,
    /// Whether pictures show their files.
    pub(crate) thumbnails: filemar_view::view_prefs::Thumbnails,
}

impl Prefs {
    /// The preferences the settings ask for now.
    pub(crate) fn read(vcx: &ViewMut<'_>, cx: &App) -> Prefs {
        let (host, general) = (vcx.host(), vcx.host().prefs(cx));
        Prefs { own: crate::PREFS.get(host.view_sections(cx)), motion: general.motion, thumbnails: general.thumbnails }
    }
}
