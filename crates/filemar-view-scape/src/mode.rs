//! Which of the crate's two views shows the list ([`ScapeMode`]), decided once per frame or event from the list's
//! mode, and what the two do differently: the scan's limits and whether it enters links, the hinterland, the overview
//! and the pose that looks at a block, roads or wires under the pointer, colors by age, the states drawn by shape,
//! the information panel and the controls' hint.

use crate::model::{self, BlockId, Camera, Scene};
use crate::{FSN, LANDSCAPE};
use filemar_core::settings::ModeId;
use filemar_fs::tree::Limits;
use filemar_ui_base::geom::Rect;

/// One of the two 3D views, which share their machinery.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum ScapeMode {
    #[default]
    Landscape,
    Fsn,
}

impl ScapeMode {
    /// The 3D view list mode `mode` is (`None`: another view shows the list).
    pub(crate) fn of(mode: ModeId) -> Option<ScapeMode> {
        if mode == LANDSCAPE {
            Some(ScapeMode::Landscape)
        } else if mode == FSN {
            Some(ScapeMode::Fsn)
        } else {
            None
        }
    }

    /// The view whose rules hold for list mode `mode`: while another view shows the list, the scene is kept for the
    /// way back by the landscape's rules.
    pub(crate) fn ruling(mode: ModeId) -> ScapeMode {
        ScapeMode::of(mode).unwrap_or_default()
    }

    /// The scan's limits: the FSN view reads the whole tree up to its budget.
    pub(crate) fn limits(self, show_hidden: bool) -> Limits {
        let limits = match self {
            ScapeMode::Landscape => Limits::default(),
            ScapeMode::Fsn => model::LIMITS,
        };
        Limits { show_hidden, ..limits }
    }

    /// Whether the scan enters linked subfolders (the FSN view's link pedestals stay empty).
    pub(crate) fn enters_links(self) -> bool {
        self == ScapeMode::Landscape
    }

    /// Whether the parent folder and the siblings stand behind the overview.
    pub(crate) fn has_hinterland(self) -> bool {
        self == ScapeMode::Landscape
    }

    /// Whether the scan takes the tags of its nodes along, and the objects show cut, hidden, link, no access, folder
    /// colors and tags by shape and material, the selection by light cones.
    pub(crate) fn shows_states(self) -> bool {
        self == ScapeMode::Fsn
    }

    /// Whether a file's color is its age (else its class, aged by its patina).
    pub(crate) fn colors_by_age(self) -> bool {
        self == ScapeMode::Fsn
    }

    /// Whether a plain click flies to what it selected, the arrow keys step through the tree, a search fades what
    /// does not lead to a match and the folders can be pruned.
    pub(crate) fn navigates_tree(self) -> bool {
        self == ScapeMode::Fsn
    }

    /// Whether the panel about the hovered item is shown (the FSN view shows everything by shapes and colors).
    pub(crate) fn has_info_panel(self) -> bool {
        self == ScapeMode::Landscape
    }

    /// The message id of the controls' hint.
    pub(crate) fn hint(self) -> &'static str {
        match self {
            ScapeMode::Landscape => filemar_i18n::tr_mark!("scape.hint"),
            ScapeMode::Fsn => filemar_i18n::tr_mark!("scape.fsn_hint"),
        }
    }

    /// The overview of the shown folder's `scene`: the landscape's, or the FSN view's fitted to the width of the
    /// view's `area`.
    pub(crate) fn overview(self, scene: &Scene, area: Rect) -> Camera {
        match self {
            ScapeMode::Landscape => model::overview(scene),
            ScapeMode::Fsn => {
                let aspect = if area.height() > 0.0 { area.width() / area.height() } else { 1.6 };
                model::fsn_overview(scene, aspect)
            }
        }
    }

    /// The camera looking at `block` of `scene`, coming from `from` (the FSN view keeps looking the same way).
    pub(crate) fn focus(self, scene: &Scene, block: BlockId, from: &Camera) -> Camera {
        match self {
            ScapeMode::Landscape => model::focus_view(scene, block),
            ScapeMode::Fsn => model::fsn_focus(scene, block, from),
        }
    }
}
