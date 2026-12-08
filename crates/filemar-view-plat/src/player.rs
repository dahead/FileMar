//! The character and how it is steered: its body, the actions held and pressed (keys), whether it runs, the
//! click-to-move goal ([`super::auto`]), the interact or tag pose and type-ahead.

use super::auto;
use crate::model::{Action, Body, Facing, Input, Level};
use crate::theme as tp;
use filemar_core::keys::Key;
use filemar_fs::listing::ItemIx;
use filemar_ui_base::keys::Pressed;
use filemar_view::core::NamedRef;
use filemar_view::explore::keys::{ActionSet, ExploreAction};
use filemar_view::view_cx::ViewRead;
use gpui::Keystroke;

/// What the character does in a pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoseKind {
    Interact,
    /// Tagging: the character blinks.
    Tag,
}

/// A pose the character strikes for a moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    pub(crate) kind: PoseKind,
    /// When it was struck.
    pub(crate) since: f64,
}

/// The character and how it is steered: its body, the held actions and the ones pressed since the
/// last step (jump, drop), whether it runs, when the last frame moved something (`None`: standing still), the
/// click-to-move goal and the item it reached that is to be opened or entered now, the pose struck last, and
/// type-ahead (the letters typed and when the last came).
#[derive(Default)]
pub(crate) struct PlayerControl {
    pub(crate) body: Body,
    pub(crate) held: ActionSet<Action>,
    pub(crate) pressed: ActionSet<Action>,
    pub(crate) run: bool,
    pub(crate) last: Option<f64>,
    pub(crate) auto: Option<auto::Goal>,
    pub(crate) pending_use: Option<ItemIx>,
    pub(crate) pose: Option<Pose>,
    typed: (String, f64),
}

impl PlayerControl {
    /// Lets go of every key (a panel opened, the view lost the focus or was left).
    pub(crate) fn release_keys(&mut self) {
        self.held.clear();
        self.pressed.clear();
    }

    /// The key of held action `a` went down (`repeat`: the key's auto-repeat).
    pub(crate) fn hold(&mut self, a: Action, repeat: bool) {
        self.held.insert(a);
        if !repeat {
            self.pressed.insert(a);
        }
        self.last = None;
    }

    /// A key went up: a held action it is bound to ends.
    pub(crate) fn key_released(&mut self, ks: &Keystroke, settings: &filemar_core::settings::Settings) {
        if let Some(action) = Key::of(ks).and_then(|key| super::PREFS.get(&settings.views).keys.action(key))
            && action.held()
        {
            self.held.remove(action);
        }
    }

    /// The input of the keys held and pressed since the last step (the pressed ones are used up).
    pub(crate) fn key_input(&mut self) -> Input {
        let (held, pressed) = (self.held, self.pressed);
        let dir = match (held.contains(Action::Left), held.contains(Action::Right)) {
            (true, false) => Some(Facing::Left),
            (false, true) => Some(Facing::Right),
            _ => None,
        };
        self.pressed.clear();
        Input {
            dir,
            run: self.run,
            jump_held: held.contains(Action::Jump),
            jump_pressed: pressed.contains(Action::Jump),
        }
    }

    /// Whether a movement key is held.
    pub(crate) fn moves_by_key(&self) -> bool {
        !self.held.is_empty()
    }

    /// Strikes a pose.
    pub(crate) fn pose(&mut self, kind: PoseKind) {
        self.pose = Some(Pose { kind, since: filemar_ui_base::anim::now() });
    }

    /// Runs to `x` (tiles), to item `item` (`then_use`: opens or enters it there).
    pub(crate) fn run_to(&mut self, x: f32, item: Option<NamedRef>, then_use: bool) {
        self.auto = Some(auto::Goal { x, item, then_use, started: filemar_ui_base::anim::now() });
        self.last = None;
    }

    /// Puts the character at `x` after the level was rebuilt (`None`: where it is), inside the level; the camera
    /// `cam` moves along.
    pub(crate) fn keep_place(&mut self, level: &Level, x: Option<f32>, cam: &mut Option<(f32, f32)>) {
        let old = self.body.x();
        let x = x.unwrap_or(old).clamp(1.0, (level.width - 1.0).max(1.0));
        if self.body.grounded() {
            self.body.place_on(level, x);
        } else {
            self.body.set_x(x);
        }
        if let Some(cam) = cam {
            cam.0 += (x - old) * crate::model::TILE_PX as f32;
        }
    }

    /// Whether letters typed now continue type-ahead.
    pub(crate) fn typing(&self, now: f64) -> bool {
        !self.typed.0.is_empty() && now - self.typed.1 < tp::TYPE_AHEAD
    }

    /// Type-ahead: adds `text` to the typed name; returns the name and the first item starting with it (else
    /// containing it).
    pub(crate) fn type_ahead(&mut self, vcx: &ViewRead<'_>, text: &str) -> (String, Option<ItemIx>) {
        let now = filemar_ui_base::anim::now();
        if now - self.typed.1 >= tp::TYPE_AHEAD {
            self.typed.0.clear();
        }
        self.typed.0.push_str(&text.to_lowercase());
        self.typed.1 = now;
        let typed = self.typed.0.clone();
        let lower = |i: ItemIx| vcx.core.listing().lower(i);
        let hit = vcx.core.shown().view().iter().copied().find(|&i| lower(i).starts_with(&typed));
        let hit = hit.or_else(|| vcx.core.shown().view().iter().copied().find(|&i| lower(i).contains(&typed)));
        (typed, hit)
    }
}
