//! The general settings as the views read them ([`ViewPrefs`]), built here and nowhere else: once at the start and
//! again after every settings change, before the windows hear of the change. This is the only place that knows
//! which of the app's settings the views get.

use filemar_core::settings::Settings;
use filemar_fs::listing::Hidden;
use filemar_ui_base::anim::Motion;
use filemar_view::view_prefs::{Stripes, Thumbnails, ViewPrefs};
use gpui::{App, Global};

/// The views' preferences for the whole process: the same for every window, as the settings are.
pub(crate) struct ViewPrefsStore(ViewPrefs);

impl Global for ViewPrefsStore {}

impl ViewPrefsStore {
    /// Sets the views' preferences from `settings` (the start, and every settings change).
    pub(crate) fn set(settings: &Settings, cx: &mut App) {
        cx.set_global(ViewPrefsStore(view_prefs(settings)));
    }

    pub(crate) fn read(cx: &App) -> &ViewPrefs {
        &cx.global::<Self>().0
    }
}

/// What the views get of `settings`.
fn view_prefs(settings: &Settings) -> ViewPrefs {
    let list = &settings.list;
    ViewPrefs {
        motion: Motion::of(settings),
        thumbnails: if list.show_thumbnails { Thumbnails::Show } else { Thumbnails::Hide },
        row_thumbnail_min: list.row_thumbnail_min,
        stripes: if list.alternating_rows { Stripes::On } else { Stripes::Off },
        scroll_lines: list.scroll_lines,
        hidden: Hidden::from_show_hidden(list.show_hidden),
        folder_colors: list.folder_colors.clone(),
        tags: list.tags.clone().unwrap_or_default(),
        favorites: settings.navigation.favorites.clone(),
        saved_searches: settings.search.saved_searches.clone(),
    }
}
