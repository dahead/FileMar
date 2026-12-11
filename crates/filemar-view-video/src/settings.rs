//! The video view's rows on the settings pages: its section of the Special views page (the hover preview on or
//! off, playing in the tiles on or off, the decoder), and the decoders the system offers as the views' workers last found them
//! ([`decoders_offered`]) – the page has no worker of its own to ask.

use super::PREFS;
use crate::model::DecoderChoice;
use filemar_core::view_sections::ViewSections;
use filemar_i18n::t;
use filemar_view::settings_rows::{SettingsRows, SettingsSpec, choice_among};
use filemar_view::view_host::VideoDecoder;
use std::sync::Mutex;

/// The view's rows on the settings pages.
pub(super) const SETTINGS: SettingsSpec = SettingsSpec { page, keys: None };

/// The decoders the system offers, as a video view's worker last found them (none before a video view was shown).
/// Process-wide: the settings page is drawn without a list to ask; bounded by the decoders filemar knows.
static OFFERED: Mutex<Vec<VideoDecoder>> = Mutex::new(Vec::new());

/// A worker found the system to offer `decoders`.
pub(crate) fn decoders_offered(decoders: &[VideoDecoder]) {
    if let Ok(mut offered) = OFFERED.lock() {
        *offered = decoders.to_vec();
    }
}

/// Its section of the Special views page.
fn page(r: &mut dyn SettingsRows, views: &ViewSections) {
    r.section(t(super::SPEC.modes[0].label));
    let p = PREFS.get(views);
    r.toggle(
        t("video.preview"),
        t("video.preview_help"),
        p.preview,
        Box::new(|s, v| _ = PREFS.change(s, |p| p.preview = v)),
    );
    r.toggle(t("video.play"), t("video.play_help"), p.play, Box::new(|s, v| _ = PREFS.change(s, |p| p.play = v)));
    let offered = OFFERED.lock().map(|offered| offered.clone()).unwrap_or_default();
    // The decoders the system offers, and the chosen one also where the system does not offer it (any more), so
    // the row shows what is stored.
    let mut options = vec![(DecoderChoice::Automatic, t("video.decoder_auto"))];
    for decoder in VideoDecoder::ALL {
        let choice = DecoderChoice::of(decoder);
        if offered.contains(&decoder) || choice == p.decoder {
            options.push((choice, decoder.label()));
        }
    }
    choice_among(r, t("video.decoder"), t("video.decoder_help"), p.decoder, &options, |s, v| {
        _ = PREFS.change(s, |p| p.decoder = v)
    });
}
