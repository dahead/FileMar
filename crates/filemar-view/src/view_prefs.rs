//! What the views read of the general settings, as one value of their own ([`ViewPrefs`]): the app builds it from
//! its settings in one place and again with every change, so no view knows how the settings are laid out. A view's
//! own preferences are not here: they are its section of the settings.

use filemar_core::folder_colors::FolderColors;
use filemar_core::navigation::FavoriteList;
use filemar_core::settings::{RowThumbnailMin, ScrollLines};
use filemar_core::tags::TagList;
use filemar_fs::listing::Hidden;
use filemar_fs::search::SavedSearch;
use filemar_ui_base::anim::Motion;

/// Whether pictures and videos show a thumbnail instead of their type's icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Thumbnails {
    #[default]
    Show,
    Hide,
}

impl Thumbnails {
    pub fn shown(self) -> bool {
        self == Thumbnails::Show
    }
}

/// Whether rows are shaded alternately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stripes {
    On,
    #[default]
    Off,
}

impl Stripes {
    pub fn on(self) -> bool {
        self == Stripes::On
    }
}

/// The general settings as the views read them.
#[derive(Clone, Debug)]
pub struct ViewPrefs {
    /// How much the views animate.
    pub motion: Motion,
    pub thumbnails: Thumbnails,
    /// The smallest icon size at which the rows of small icons show thumbnails.
    pub row_thumbnail_min: RowThumbnailMin,
    pub stripes: Stripes,
    /// Rows scrolled per mouse wheel notch.
    pub scroll_lines: ScrollLines,
    /// Whether hidden items are shown.
    pub hidden: Hidden,
    /// The colors the user gave folders.
    pub folder_colors: FolderColors,
    /// The tags in display order.
    pub tags: TagList,
    pub favorites: FavoriteList,
    /// The saved searches in the navigation pane's order.
    pub saved_searches: Vec<SavedSearch>,
}

impl ViewPrefs {
    /// Whether the rows of small icons (details, list and columns views) with icons `icon` points large show
    /// thumbnails: when they are on and the icons are large enough.
    pub fn row_thumbnails(&self, icon: f32) -> bool {
        self.thumbnails.shown() && self.row_thumbnail_min.shows(icon)
    }
}
