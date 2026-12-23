//! The search dog in the level ([`Dog`]): while the filter has text it runs ahead to the next match in the list's
//! order, sits down beside it and barks; when the character comes to a match, it runs on to the next one, after the last
//! one to the first. While the match is outside the picture it waits at the picture's edge and looks that way.
//! Without a match it sits beside the character and shakes its head. A click on it brings the character to its match.

use super::Stage;
use super::art::{self, DogFrame};
use super::course::Course;
use super::finds::{FindMark, Finds};
use super::puffs::Puffs;
use super::render::{Canvas, Ink, blit};
use crate::model::{Body, Dog, DogStep, Facing, GROUND, Level, Pace, Placed, Spot, TILE_PX, Wait};
use crate::theme as tp;
use filemar_fs::listing::ItemIx;
use filemar_i18n::t;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size};
use filemar_view::core::NamedRef;
use filemar_view::explore::plate::{PlateLine, PlateSide, paint_plate};
use filemar_view::view_cx::{ViewMut, ViewRead};

const T: f32 = TILE_PX as f32;
/// How far beside its match, and beside the character when there is none, it sits (tiles).
const BESIDE_MATCH: f32 = 0.7;
const BESIDE_CHARACTER: f32 = 1.3;
/// How far its place may move before it follows: beside a match, at the picture's edge and beside the character
/// (tiles).
const NEAR_MATCH: f32 = 0.05;
const NEAR_EDGE: f32 = 1.0;
const NEAR_CHARACTER: f32 = 1.5;
/// How long it shakes its head, and how long each turn of it takes (seconds).
const SHAKES: f64 = 1.2;
const SHAKE: f64 = 0.15;
/// What it says when there is no match.
const PUZZLED: &str = "?";

/// The dog while the filter has text.
#[derive(Default)]
pub(crate) struct SearchDog {
    out: Option<Outing>,
}

/// The dog on its search.
struct Outing {
    dog: Dog,
    /// Its match.
    goal: Option<NamedRef>,
    /// Whether it is at its match, not waiting for it to come into the picture.
    at_goal: bool,
    /// The time of the last frame, and when it sat down puzzled.
    last: Option<f64>,
    puzzled: Option<f64>,
    now: f64,
}

/// What the dog's step in a frame looks at.
pub(super) struct Search<'a> {
    pub(crate) course: &'a Course,
    pub(crate) finds: &'a Finds,
    pub(crate) character: &'a Body,
    /// What the level's picture shows (tiles, without the bars over it); `None`: not known yet.
    pub(crate) picture: Option<Rect>,
    pub(crate) pace: Pace,
}

/// The dog as drawn: its feet (level pixels), its frame and the way it faces.
#[derive(Clone, Copy)]
pub(super) struct DogDraw {
    feet: V2,
    frame: DogFrame,
    facing: Facing,
}

impl SearchDog {
    /// Another text is searched for: its match is chosen anew.
    pub(crate) fn search_anew(&mut self) {
        if let Some(out) = &mut self.out {
            out.goal = None;
        }
    }

    /// Another level: it comes out anew beside the character.
    pub(crate) fn call_back(&mut self) {
        self.out = None;
    }

    /// The level was laid out anew.
    pub(crate) fn settle(&mut self, level: &Level) {
        if let Some(out) = &mut self.out {
            out.dog.settle(level);
        }
    }

    /// Moves the dog on to the frame at `now`; returns whether the next frame moves on.
    pub(super) fn follow(&mut self, vcx: &mut ViewMut<'_>, s: &Search<'_>, now: f64, puffs: &mut Puffs) -> bool {
        if !s.finds.searching() {
            self.out = None;
            return false;
        }
        // A level just built has its matches found in the next frame.
        if !s.finds.fits(s.course) || s.course.level_items(&vcx.read()).is_none() {
            return true;
        }
        let level = &s.course.level;
        let out = self.out.get_or_insert_with(|| Outing::beside(level, s.character));
        let goal = out.next_goal(vcx, s);
        match goal {
            Some(goal) => {
                let place = goal.spot.beside(BESIDE_MATCH);
                out.at_goal = s.picture.is_none_or(|p| p.contains(v2(place.x, place.y)));
                match s.picture.filter(|_| !out.at_goal) {
                    None => out.dog.send(place, Wait::Sitting, NEAR_MATCH),
                    Some(picture) => out.dog.send(edge_towards(level, picture, place), Wait::Sitting, NEAR_EDGE),
                }
            }
            None => {
                out.at_goal = false;
                if s.character.grounded() {
                    out.dog.send(beside(level, s.character), Wait::Puzzled, NEAR_CHARACTER);
                }
            }
        }
        // At the edge it looks to its match, else at the character.
        let looks_to = goal.filter(|_| !out.at_goal).map_or(s.character.x(), |g| g.spot.x);
        out.dog.look_to(looks_to);
        let dt = out.last.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        out.now = now;
        let running = match out.dog.step(level, s.pace, dt) {
            DogStep::Runs => true,
            DogStep::Waits => false,
            DogStep::Appeared(from, to) => {
                puffs.jump(from, to, s.pace);
                true
            }
        };
        out.last = running.then_some(now);
        let shaking = match out.dog.waiting() {
            Some(Wait::Puzzled) => {
                let since = *out.puzzled.get_or_insert(now);
                s.pace == Pace::Moving && now - since < SHAKES
            }
            Some(Wait::Sitting) | None => {
                out.puzzled = None;
                false
            }
        };
        running || shaking
    }

    /// The dog as drawn this frame (`pace`: without motion it does not shake its head).
    pub(super) fn draw(&self, pace: Pace) -> Option<DogDraw> {
        let out = self.out.as_ref()?;
        let body = out.dog.body();
        let frame = match out.dog.waiting() {
            Some(_) => DogFrame::Sitting,
            None if body.airborne() => DogFrame::Leaping,
            None => DogFrame::running(body.walked()),
        };
        let shaken = out.puzzled.map(|since| out.now - since).filter(|&t| t < SHAKES && pace == Pace::Moving);
        let turned = shaken.is_some_and(|t| (t / SHAKE) as u32 % 2 == 1);
        let facing = if turned { body.facing().turned() } else { body.facing() };
        Some(DogDraw { feet: v2(body.x() * T, body.y() * T), frame, facing })
    }

    /// The match it leads to.
    pub(crate) fn goal(&self, vcx: &mut ViewMut<'_>, course: &Course) -> Option<Placed> {
        let item = vcx.core.resolve_named(&mut self.out.as_ref()?.goal?)?;
        course.level_items(&vcx.read())?.targets().find(|t| t.item == item)
    }
}

impl Outing {
    /// The dog coming out beside the character.
    fn beside(level: &Level, character: &Body) -> Outing {
        let dog = Dog::at(level, beside(level, character));
        Outing { dog, goal: None, at_goal: false, last: None, puzzled: None, now: 0.0 }
    }

    /// The match it leads to now: the next one after the match the character stands at, else the one before.
    fn next_goal(&mut self, vcx: &mut ViewMut<'_>, s: &Search<'_>) -> Option<Placed> {
        let item = self.goal.as_mut().and_then(|g| vcx.core.resolve_named(g));
        let stood_at = s.course.at.and_then(|at| s.course.level.placed(at)).map(|t| t.item);
        let matches = |item: ItemIx| s.finds.mark(item) == FindMark::Match;
        let kept = item.filter(|&i| matches(i) && !stood_at.is_some_and(matches));
        let kept = kept.and_then(|i| s.course.level.targets().find(|t| t.item == i));
        let goal = kept.or_else(|| {
            let from = s.course.row_at(s.character.spot());
            s.finds.beside(&s.course.level, from, Facing::Right)
        });
        self.goal = goal.map(|t| vcx.core.content().named_ref(t.item));
        goal
    }
}

/// Where the dog sits beside the character: on the same floor, behind it, or before it where there is no room.
fn beside(level: &Level, character: &Body) -> Spot {
    let spot = character.spot();
    let behind = -character.facing().sign() * BESIDE_CHARACTER;
    let near = [spot.beside(behind), spot.beside(-behind)];
    near.into_iter().find(|&at| at.x > 0.0 && at.x < level.width && level.carries(at)).unwrap_or(spot)
}

/// Where in `picture` (tiles) the dog waits for `place`, which lies outside: at the edge on that side, on the ground
/// or in the tunnel of the place where the picture shows it.
fn edge_towards(level: &Level, picture: Rect, place: Spot) -> Spot {
    let x = place.x.clamp(picture.left(), picture.right().max(picture.left()));
    let long = Spot { x, y: place.y.max(GROUND) };
    if picture.contains(v2(x, long.y)) {
        return level.floor_under(long);
    }
    level.floor_under(Spot { x, y: place.y.clamp(picture.top(), picture.bottom().max(picture.top())) })
}

/// Paints the dog with the camera at `cam`.
pub(super) fn paint(c: &mut Canvas, dog: &DogDraw, cam: V2, accent: u32) {
    let tex = art::art().dog(dog.frame);
    // The art faces right.
    let ink = Ink { flip: dog.facing == Facing::Left, ..Ink::new(accent) };
    blit(c, tex, dog.feet.x - cam.x - tex.w as f32 / 2.0, dog.feet.y - cam.y - tex.h as f32, 1.0, ink);
}

impl Stage<'_> {
    /// The dog's place in window coordinates.
    fn dog_rect(&self) -> Option<Rect> {
        let feet = self.dog.out.as_ref()?.dog.body().spot();
        let at = self.screen_at(feet.x * T, feet.y * T);
        let (half, height) = (art::DOG_W as f32 / 2.0 * self.paint.px, art::DOG_H as f32 * self.paint.px);
        Some(Rect::from_min_max(v2(at.x - half, at.y - height), v2(at.x + half, at.y)))
    }

    /// Whether the dog is under window position `p`.
    pub(super) fn dog_under(&self, p: V2) -> bool {
        self.dog_rect().is_some_and(|r| r.contains(p))
    }

    /// What the dog says while it waits: it barks at its match (not once the character is there and the name's plate
    /// stands over it), or it is puzzled.
    pub(super) fn paint_bark(&self, vcx: &ViewRead<'_>, pt: &mut Painter) {
        let (Some(out), Some(rect)) = (&self.dog.out, self.dog_rect()) else { return };
        let text = match out.dog.waiting() {
            Some(Wait::Sitting) if out.at_goal && !self.dog_met(vcx, out) => t("plat.dog_barks"),
            Some(Wait::Puzzled) => PUZZLED,
            Some(Wait::Sitting) | None => return,
        };
        let at = v2(rect.center().x, rect.top() - 2.0);
        let line = [PlateLine::new(text, Size::Small, self.prefs.plate.text)];
        paint_plate(pt, at, &line, self.prefs.plate.fill, PlateSide::Above, tp::LABEL_MAX);
    }

    /// Whether the character stands at the dog's match.
    fn dog_met(&self, vcx: &ViewRead<'_>, out: &Outing) -> bool {
        let stood_at = self.course.focus_item(vcx).and_then(|item| self.course.item_spot(vcx, item));
        stood_at.is_some_and(|spot| spot.distance(out.dog.body().spot()) < 2.0 * BESIDE_MATCH)
    }
}
