//! The character and how it is steered: its body, the actions held and pressed (keys), whether it runs, the
//! click-to-move goal ([`super::auto`]), the interact or tag pose and type-ahead.

use super::auto;
use super::prefs::Prefs;
use crate::model::{Action, Body, Facing, Input, Level, Spot, TILE_PX};
use crate::theme as tp;
use filemar_core::keys::Key;
use filemar_fs::listing::ItemIx;
use filemar_ui_base::geom::V2;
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

/// The tag key held down: every item the character comes to takes the state the first one got (tagged or not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Brush {
    Tags,
    Untags,
}

impl Brush {
    /// The brush whose first item ended up `tagged`.
    pub(crate) fn after(tagged: bool) -> Brush {
        if tagged { Brush::Tags } else { Brush::Untags }
    }

    /// Whether the items it reaches end up tagged.
    pub(crate) fn tags(self) -> bool {
        match self {
            Brush::Tags => true,
            Brush::Untags => false,
        }
    }
}

/// The character picked up with the mouse: where the pointer holds it (window coordinates). It hangs there until the
/// button goes up and is put down on the floor below that spot.
pub(crate) struct Lifted {
    pub(crate) at: V2,
}

/// Type-ahead: the letters typed (lower case) and when the last one came.
struct Typed {
    text: String,
    at: f64,
}

/// The character and how it is steered: its body, the held actions and the ones pressed since the
/// last step (jump, drop), whether it runs, when the last frame moved something (`None`: standing still), the
/// click-to-move goal and the item it reached that is to be opened or entered now, the pose struck last,
/// type-ahead, whether the mouse holds it, and the brush of the tag key held down.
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
    typed: Option<Typed>,
    pub(crate) lifted: Option<Lifted>,
    pub(crate) brush: Option<Brush>,
}

impl PlayerControl {
    /// Lets go of every key (a panel opened, the view lost the focus or was left).
    pub(crate) fn release_keys(&mut self) {
        self.held.clear();
        self.pressed.clear();
        self.brush = None;
    }

    /// The key of held action `a` went down (`repeat`: the key's auto-repeat).
    pub(crate) fn hold(&mut self, a: Action, repeat: bool) {
        self.held.insert(a);
        if !repeat {
            self.pressed.insert(a);
        }
        self.last = None;
    }

    /// A key went up: a held action it is bound to ends, the tag key's brush too.
    pub(crate) fn key_released(&mut self, ks: &Keystroke, prefs: &Prefs) {
        match Key::of(ks).and_then(|key| prefs.own.keys.action(key)) {
            Some(Action::Tag) => self.brush = None,
            Some(action) if action.held() => self.held.remove(action),
            _ => {}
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

    /// Runs to `spot`, to item `item`.
    pub(crate) fn run_to(&mut self, spot: Spot, item: Option<NamedRef>, arrival: auto::Arrival) {
        self.auto = Some(auto::Goal { spot, item, arrival, started: filemar_ui_base::anim::now() });
        self.last = None;
    }

    /// Puts the character at `spot` after the level was rebuilt (`None`: where it is), inside the level; the camera
    /// `cam` moves along.
    pub(crate) fn keep_place(&mut self, level: &Level, spot: Option<Spot>, cam: &mut Option<V2>) {
        let old = self.body.spot();
        let spot = spot.unwrap_or(old);
        let x = spot.x.clamp(1.0, (level.width - 1.0).max(1.0));
        if self.body.grounded() {
            self.body.place_on(level, Spot { x, ..spot });
        } else {
            self.body.set_x(x);
        }
        if let Some(cam) = cam {
            let new = self.body.spot();
            cam.x += (new.x - old.x) * TILE_PX as f32;
            cam.y += (new.y - old.y) * TILE_PX as f32;
        }
    }

    /// Whether letters typed now continue type-ahead.
    pub(crate) fn typing(&self, now: f64) -> bool {
        self.typed.as_ref().is_some_and(|t| now - t.at < tp::TYPE_AHEAD)
    }

    /// Type-ahead: adds `text` to the typed name; returns the name and the first item starting with it (else
    /// containing it).
    pub(crate) fn type_ahead(&mut self, vcx: &ViewRead<'_>, text: &str) -> (String, Option<ItemIx>) {
        let now = filemar_ui_base::anim::now();
        let mut typed = self.typed.take().filter(|t| now - t.at < tp::TYPE_AHEAD).map(|t| t.text).unwrap_or_default();
        typed.push_str(&text.to_lowercase());
        self.typed = Some(Typed { text: typed.clone(), at: now });
        let lower = |i: ItemIx| vcx.core.listing().lower(i);
        let hit = vcx.core.shown().view().iter().copied().find(|&i| lower(i).starts_with(&typed));
        let hit = hit.or_else(|| vcx.core.shown().view().iter().copied().find(|&i| lower(i).contains(&typed)));
        (typed, hit)
    }
}
