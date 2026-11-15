//! Surfaces of a plugin (API 0.9): what it shows itself; see `filemar_plugin_api::abi::FmSurface`.

use super::FormField;
use serde::{Deserialize, Serialize};

/// Something a plugin shows itself: a view, a page of the preview pane or a pane of the navigation pane.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Surface {
    pub id: String,
    pub title: String,
    /// Icon id; empty: none.
    pub icon: String,
    /// `SURFACE_VIEW`, `SURFACE_PREVIEW_PANE` or `SURFACE_NAVIGATION_PANE`.
    pub place: u32,
    /// `SURFACE_FOLDERS` / `SURFACE_ROOTS`.
    pub targets: u32,
    pub content: SurfaceContent,
}

/// What a surface holds.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum SurfaceContent {
    /// The children of the node `node` (its path), shown with the profile `profile` (empty: the root's), as a
    /// tree when `tree`.
    Nodes { node: String, profile: String, tree: bool },
    /// Controls, top to bottom.
    Widgets(Vec<FormField>),
    /// A canvas the plugin draws; `hover`: the pointer's moves come while no button is held too.
    Canvas { hover: bool },
}

// The ranges of number controls are finite (checked when they are read), so equality is total.
impl Eq for Surface {}
impl Eq for SurfaceContent {}
