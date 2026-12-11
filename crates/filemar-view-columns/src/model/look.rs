//! What the column view keeps in its section of a tab's look: the size of the rows' icons, which zoom changes.

use filemar_core::settings::ClassicMode;
use filemar_core::zoom::ZoomChange;
use serde::{Deserialize, Serialize};

/// The size of the rows' icons in points: one of the details view's zoom steps. The rows are as high as the icon
/// needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct IconSize(u32);

impl IconSize {
    /// The size the view starts with.
    pub(crate) const STANDARD: IconSize = IconSize(16);

    pub(crate) fn as_points(self) -> f32 {
        self.0 as f32
    }

    /// The size after `change`: a zoom step of the details view, or the size the view starts with; `None` where
    /// nothing changes.
    pub(crate) fn changed(self, change: ZoomChange) -> Option<IconSize> {
        ClassicMode::Details.zoom_change(self.0, Self::STANDARD.0, change).map(IconSize)
    }
}

impl Default for IconSize {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// The view's section of a tab's look.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ColumnsLook {
    icon: IconSize,
}

impl ColumnsLook {
    /// The icon size, within the zoom range (a file another version wrote may hold any size).
    pub(crate) fn icon(&self) -> IconSize {
        IconSize(ClassicMode::Details.clamp_zoom(self.icon.0))
    }

    pub(crate) fn set_icon(&mut self, icon: IconSize) {
        self.icon = icon;
    }
}
