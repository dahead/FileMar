//! What the view keeps of the settings ([`Prefs`]): read when the settings are new to the view, so painting and
//! input derive nothing from them.

use crate::model::{Action, Pace, PlatSettings};
use crate::theme as tp;
use filemar_ui_base::anim::Motion;
use filemar_view::explore::plate::Plate;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_prefs::Thumbnails;
use gpui::App;
use std::sync::Arc;

/// The settings as the view reads them while painting and taking input.
#[derive(Clone)]
pub(crate) struct Prefs {
    /// The colors of labels on plates.
    pub(crate) plate: Plate,
    /// The view's own preferences: its section of the settings.
    pub(crate) own: Arc<PlatSettings>,
    /// How much the view animates.
    pub(crate) motion: Motion,
    /// Whether the pictures on the walls show their files.
    pub(crate) thumbnails: Thumbnails,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs::of(Arc::default(), Motion::default(), Thumbnails::default())
    }
}

impl Prefs {
    fn of(own: Arc<PlatSettings>, motion: Motion, thumbnails: Thumbnails) -> Prefs {
        let plate = if own.high_contrast { Plate::HIGH_CONTRAST } else { tp::PLATE_LOOK };
        Prefs { plate, own, motion, thumbnails }
    }

    /// The preferences the settings ask for now.
    pub(crate) fn read(vcx: &ViewMut<'_>, cx: &App) -> Prefs {
        let (host, general) = (vcx.host(), vcx.host().prefs(cx));
        Prefs::of(crate::PREFS.get(host.view_sections(cx)), general.motion, general.thumbnails)
    }

    /// Whether the character, lifts, springs and the search dog take their time (with reduced motion they do not).
    pub(crate) fn pace(&self) -> Pace {
        if self.motion.transitions_off() { Pace::AtOnce } else { Pace::Moving }
    }

    /// The key bound to `a`, as shown to the user.
    pub(crate) fn key_label(&self, a: Action) -> &'static str {
        self.own.keys.get(a).label()
    }
}
