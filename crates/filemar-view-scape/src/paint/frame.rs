//! One frame's view of the parts: [`Frame`] borrows what painting reads (the scene, the scan, the camera, the effects,
//! the FSN view's state, the hover, the drop and the picks), so the painting code reads the parts without the view's
//! state, and answers the questions every painter asks about a block.

use crate::input::Press;
use crate::looks::{Body, State};
use crate::model::{Block, BlockId, Look, Owner};
use crate::picked::Picked;
use crate::theme::{self as sm, ScapeColors};
use crate::{Effects, FsnState, Rig, ScapeCanvas, ScapeMode, SceneKey, Stage, Survey};
use filemar_fs::tree::NodeFlag;
use filemar_ui_base::color::RgbExt;
use filemar_view::view_cx::ViewRead;
use filemar_view::view_parts::{DropState, Hover};
use gpui::Rgba;

/// What a frame paints from, read.
pub(crate) struct Frame<'a> {
    pub(crate) stage: &'a Stage,
    pub(crate) survey: &'a Survey,
    pub(crate) rig: &'a Rig,
    pub(crate) paint: &'a ScapeCanvas,
    pub(crate) fx: &'a Effects,
    pub(crate) fsn: &'a FsnState,
    pub(crate) hover: &'a Hover<BlockId>,
    pub(crate) drops: &'a DropState<BlockId, Press>,
    pub(crate) picked: &'a Picked,
    /// What the scene of the list as it is now is built from.
    pub(crate) key: SceneKey,
    /// The view the frame is painted for.
    pub(crate) mode: ScapeMode,
}

impl Frame<'_> {
    /// The block that carries the strong light cone (see `Stage::current`).
    pub(crate) fn current(&self, vcx: &ViewRead<'_>) -> BlockId {
        self.stage.current(vcx, self.key, self.picked)
    }

    /// Whether the item `owner` stands for is selected (or picked).
    pub(crate) fn is_selected(&self, vcx: &ViewRead<'_>, owner: Owner) -> bool {
        self.picked.is_selected(vcx, owner)
    }

    /// The name shown for `owner`.
    pub(crate) fn name<'a>(&'a self, vcx: &'a ViewRead<'_>, owner: Owner) -> &'a str {
        self.survey.name(vcx, owner)
    }

    /// Whether block `b` fades in the FSN view's search.
    pub(crate) fn search_faded(&self, b: BlockId) -> bool {
        self.fx.beams.faded(b)
    }

    /// Whether block `b` is the platform of a subfolder along the chosen road.
    pub(crate) fn on_road(&self, b: BlockId) -> bool {
        self.fx.roads.on_road(&self.stage.scene, b)
    }

    /// Whether block `b` is the platform of the folder the chosen road starts at.
    pub(crate) fn road_parent(&self, b: BlockId) -> bool {
        self.fx.roads.starts_at(&self.stage.scene, b)
    }

    /// The state of `block` in the FSN view.
    pub(crate) fn state(&self, vcx: &ViewRead<'_>, block: &Block, c: &ScapeColors) -> State {
        let f = block.flags;
        let states = &self.fsn.states;
        let body = if states.cut(vcx, block.owner) {
            Body::Wire
        } else if f.has(NodeFlag::Link) {
            Body::Shell
        } else if f.has(NodeFlag::Hidden) {
            Body::Glass
        } else {
            Body::Solid
        };
        let denied = f.has(NodeFlag::Denied);
        let material = if denied {
            Some(c.denied)
        } else if f.has(NodeFlag::Foreign) {
            Some(c.foreign)
        } else {
            None
        };
        let sides = if block.is_platform() { states.folder_color(vcx, block.owner).map(RgbExt::to_rgba) } else { None };
        let tags = states.tags(vcx, block.owner);
        State { body, material, sides, tags, denied }
    }

    /// The color of a block of `look` aged `patina`: in the FSN view a file's color is its age, as in the original;
    /// everything else takes on its patina.
    pub(crate) fn color(&self, look: Look, patina: f32, c: &ScapeColors) -> Rgba {
        let base = match look {
            Look::File(_) if self.mode.colors_by_age() => return c.age(patina),
            Look::Platform { read: true } => c.platform,
            Look::Platform { read: false } => c.platform_unread,
            Look::File(class) => c.file(class),
        };
        sm::patina(base, patina, c.dust)
    }
}
