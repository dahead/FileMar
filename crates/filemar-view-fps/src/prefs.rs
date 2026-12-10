//! What the view keeps of the settings ([`Prefs`]): read when the settings are new to the view, so painting and
//! input derive nothing from them.

use crate::model::{Action, FpsSettings};
use crate::theme as tf;
use filemar_ui_base::anim::Motion;
use filemar_view::explore::plate::Plate;
use filemar_view::view_cx::ViewMut;
use gpui::App;
use std::sync::Arc;

/// The settings as the view reads them while painting and taking input.
#[derive(Clone)]
pub(crate) struct Prefs {
    /// The colors of labels on plates.
    pub(crate) plate: Plate,
    /// The view's own preferences: its section of the settings.
    pub(crate) own: Arc<FpsSettings>,
    /// How much the view animates.
    pub(crate) motion: Motion,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs::of(Arc::default(), Motion::default())
    }
}

impl Prefs {
    fn of(own: Arc<FpsSettings>, motion: Motion) -> Prefs {
        let plate = if own.high_contrast { Plate::HIGH_CONTRAST } else { tf::PLATE_LOOK };
        Prefs { plate, own, motion }
    }

    /// The preferences the settings ask for now.
    pub(crate) fn read(vcx: &ViewMut<'_>, cx: &App) -> Prefs {
        let host = vcx.host();
        Prefs::of(crate::PREFS.get(host.view_sections(cx)), host.prefs(cx).motion)
    }

    /// The name of the key bound to action `a`.
    pub(crate) fn key_label(&self, a: Action) -> &'static str {
        self.own.keys.get(a).label()
    }
}
