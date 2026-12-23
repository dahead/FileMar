//! A level: the items of (a part of) a folder in storeys. Units are tiles (16 pixels), `y` grows downwards. The files
//! stand on the ground and on platforms above it, the folders are openings in tunnels under it; the ground and the
//! tunnels run from one end of the level to the other without gaps, so nobody falls out of it. Every floor is open
//! from below: who jumps passes it and lands on top. Along its length a level is a row of sections, each with its own
//! lift, spring (`section`) and background. At the left end is the way up to the parent folder (or back to the
//! previous part), at the right end the way on (the next part, the next folder beside this one or the level's start),
//! on the ground and in every tunnel. The level only answers questions about itself;
//! [`Arrangement`](super::plan::Arrangement) lays it out.

use super::body::Facing;
use super::opening::Opening;
use super::section::{Climb, Lift, Section, Spring};
use super::spot::Spot;
use super::storey::{GROUND, SAME_HEIGHT, STOREY_H, Storey};
use super::zone::ZoneName;
use filemar_fs::listing::{ItemIx, Row, Rows};

/// Pixels per tile.
pub(crate) const TILE_PX: usize = 16;
/// The space at the start (with the way up in it) and at the end (with the way on).
pub(super) const START: f32 = 7.0;
pub(super) const END: f32 = 7.0;
/// The width of a section's lift shaft, of the stretch beside it that holds its items, and of both.
pub(super) const SHAFT_W: f32 = 3.0;
pub(super) const STRETCH_W: f32 = 16.0;
pub(super) const SECTION_W: f32 = SHAFT_W + STRETCH_W;
/// Where the way up (or back) stands on the ground.
pub(crate) const WAY_UP: Spot = Spot::on_ground(3.0);
/// The width of a file's slot.
pub(crate) const FILE_W: f32 = 2.0;
/// The most items in one part of a level.
const PART_ITEMS: usize = 200;
/// How close (tiles) the character must stand to a way at either end to take it.
const WAY_REACH: f32 = 1.6;
/// How far beyond a platform's end the character still stands on it.
pub(super) const LEDGE: f32 = 0.25;
/// How far up or down a step to a neighboring floor may go (tiles): half a tile a platform may be raised.
pub(super) const STEP: f32 = 0.5 + SAME_HEIGHT;

/// A stretch of the level along `x`, from `x0` up to `x1` (tiles).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub x0: f32,
    pub x1: f32,
}

impl Span {
    /// Whether `x` lies in the stretch.
    pub(crate) fn contains(self, x: f32) -> bool {
        x >= self.x0 && x < self.x1
    }

    /// Whether a floor along the stretch carries who stands at `x`: a little beyond its ends as well.
    pub(super) fn carries(self, x: f32) -> bool {
        x > self.x0 - LEDGE && x < self.x1 + LEDGE
    }
}

/// A part of a folder's level: a folder with more items than one level holds is cut into parts of
/// [`PART_ITEMS`] items in the list's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PartIx(usize);

impl PartIx {
    /// The part that shows list row `row`.
    pub(crate) fn of(row: Row) -> PartIx {
        PartIx(row.as_usize() / PART_ITEMS)
    }

    /// How many parts the level of a list of `shown` items has (at least one).
    pub(crate) fn count(shown: usize) -> usize {
        shown.div_ceil(PART_ITEMS).max(1)
    }

    /// The parts of the level of a list of `shown` items, in order.
    pub(crate) fn all(shown: usize) -> impl Iterator<Item = PartIx> {
        (0..Self::count(shown)).map(PartIx)
    }

    /// The last part of the level of a list of `shown` items.
    pub(crate) fn last(shown: usize) -> PartIx {
        PartIx(Self::count(shown) - 1)
    }

    /// The part's number as the user counts: the first is 1.
    pub(crate) fn number(self) -> usize {
        self.0 + 1
    }

    /// The part before this one.
    pub(crate) fn prev(self) -> Option<PartIx> {
        self.0.checked_sub(1).map(PartIx)
    }

    /// The part after this one in the level of a list of `shown` items.
    pub(crate) fn next(self, shown: usize) -> Option<PartIx> {
        (self.0 + 1 < Self::count(shown)).then_some(PartIx(self.0 + 1))
    }

    /// The list row of the part's first item.
    pub(crate) fn first_row(self) -> Row {
        Row::new(self.0 * PART_ITEMS)
    }

    /// The list rows the part shows of a list of `shown` items.
    pub(crate) fn rows(self, shown: usize) -> Rows {
        let start = (self.0 * PART_ITEMS).min(shown);
        Rows::new(Row::new(start), Row::new((start + PART_ITEMS).min(shown)))
    }
}

/// An end of the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LevelEnd {
    /// The left end, with the way up or back.
    Start,
    /// The right end, with the way on.
    End,
}

/// The place of a file object in a level's objects, in the list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ObjectIx(usize);

/// The place of a folder's opening in a level's openings, in the list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct OpeningIx(usize);

/// What the character can stand at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Target {
    File(ObjectIx),
    Folder(OpeningIx),
}

/// What a level knows of any target: its item, where it stands and its row in the list's order (over all parts).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    pub item: ItemIx,
    pub spot: Spot,
    pub pos: Row,
}

/// The place of a zone in a level, in the list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ZoneIx(pub(super) usize);

impl ZoneIx {
    /// How many zones come before it.
    pub(crate) fn place(self) -> usize {
        self.0
    }
}

/// The place of a section in a level, from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SectionIx(usize);

impl SectionIx {
    /// How many sections lie left of it.
    pub(crate) fn place(self) -> usize {
        self.0
    }
}

/// How the sections meet at a place of the level: the section it lies in, the nearer neighbor, and how much of the
/// neighbor's look shows there (0 deep inside the section, rising to one half right at the border, so both sides of
/// a border agree).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SectionMix {
    pub section: SectionIx,
    pub other: SectionIx,
    pub share: f32,
}

/// A placed file or stack in its slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Object {
    pub item: ItemIx,
    pub hidden: bool,
    /// Where it stands: the middle of its slot.
    pub spot: Spot,
    pub slot: Span,
    /// Its row in the list's order (over all parts).
    pub pos: Row,
    pub count: u32,
    pub fanned: bool,
}

/// A stretch of neighboring files of one zone and what carries it: a platform in the air, or a piece of the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Platform {
    pub span: Span,
    /// The height of its top.
    pub y: f32,
    pub storey: Storey,
    pub zone: ZoneIx,
    /// Its first file (or stack).
    pub first: ItemIx,
}

impl Platform {
    /// Whether it hangs in the air (else it is a piece of the ground).
    pub(crate) fn floats(&self) -> bool {
        self.storey > Storey::GROUND
    }

    /// Whether who stands at `spot` stands on it.
    pub(crate) fn bears(&self, spot: Spot) -> bool {
        (self.y - spot.y).abs() < SAME_HEIGHT && self.span.carries(spot.x)
    }
}

/// A zone of the level's files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zone {
    pub name: ZoneName,
    /// The list row of the zone's first file in the level.
    pub pos: Row,
}

/// Where a zone's name stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignPlace {
    /// On a tag over the files of a platform.
    OverFiles,
    /// Small on the edge of a tunnel's floor.
    FloorEdge,
}

/// A zone's name in the level: over the start of its first platform in each section, or on a tunnel's floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ZoneSign {
    pub name: ZoneName,
    pub place: SignPlace,
    /// The stretch of floor it may take.
    pub span: Span,
    pub floor: f32,
}

/// A secret area: a run of hidden files standing side by side at one height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Secret {
    pub span: Span,
    /// The top of what its files stand on.
    pub floor: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Level {
    pub width: f32,
    /// How many tunnels lie under the ground.
    pub tunnels: usize,
    /// From the left to the right.
    pub sections: Vec<Section>,
    /// The files and the folders, each in the list's order.
    pub objects: Vec<Object>,
    pub openings: Vec<Opening>,
    pub platforms: Vec<Platform>,
    /// The files' zones in the list's order.
    pub zones: Vec<Zone>,
    pub signs: Vec<ZoneSign>,
    pub secrets: Vec<Secret>,
}

impl Level {
    /// Where the way on at the right end stands on the ground.
    pub(crate) fn way_on(&self) -> Spot {
        Spot::on_ground(self.width - END / 2.0)
    }

    /// The way at end `end` on the ground or in the tunnel whose floor is nearest to height `y`.
    pub(crate) fn way(&self, end: LevelEnd, y: f32) -> Spot {
        let way = match end {
            LevelEnd::Start => WAY_UP,
            LevelEnd::End => self.way_on(),
        };
        Spot { y: y.clamp(GROUND, self.lowest_floor()), ..way }
    }

    /// The end whose way the character standing at `spot` can take: near the way or beyond it, up to the level's edge.
    pub(crate) fn way_at(&self, spot: Spot) -> Option<LevelEnd> {
        if spot.y < GROUND - SAME_HEIGHT {
            None
        } else if spot.x < WAY_UP.x + WAY_REACH {
            Some(LevelEnd::Start)
        } else if spot.x > self.way_on().x - WAY_REACH {
            Some(LevelEnd::End)
        } else {
            None
        }
    }

    /// The floors that run through the whole level, from the ground down.
    pub(crate) fn long_floors(&self) -> impl Iterator<Item = f32> + use<> {
        (0..=self.tunnels).map(|n| Storey::below(n).floor())
    }

    /// The deepest tunnel's floor (without tunnels: the ground).
    pub(crate) fn lowest_floor(&self) -> f32 {
        Storey::below(self.tunnels).floor()
    }

    /// The highest platform's top (without platforms: the ground).
    pub(crate) fn highest_floor(&self) -> f32 {
        self.platforms.iter().map(|p| p.y).fold(GROUND, f32::min)
    }

    /// The lifts from the left to the right.
    pub(super) fn lifts(&self) -> impl Iterator<Item = &Lift> {
        self.sections.iter().filter_map(|s| s.lift.as_ref())
    }

    /// The lift whose shaft `x` lies in.
    pub(crate) fn lift_at(&self, x: f32) -> Option<&Lift> {
        self.lifts().find(|l| l.shaft.contains(x))
    }

    /// `x`, or when a lift's shaft or the spring beside it is there the nearest place `gap` tiles beside them: there
    /// one jumps and drops between the ground and the tunnels.
    pub(super) fn beside_shaft(&self, x: f32, gap: f32) -> f32 {
        let taken = self.sections.iter().filter_map(|s| {
            let shaft = s.lift.as_ref()?.shaft;
            Some(Span { x0: shaft.x0 - gap, x1: s.spring.map_or(shaft.x1, |spring| spring.slot.x1) + gap })
        });
        match taken.into_iter().find(|t| t.contains(x)) {
            Some(t) if x < f32::midpoint(t.x0, t.x1) => t.x0,
            Some(t) => t.x1,
            None => x,
        }
    }

    /// The platform in the air that who stands at `spot` stands on.
    pub(crate) fn platform_under(&self, spot: Spot) -> Option<Platform> {
        self.platforms.iter().copied().find(|p| p.floats() && p.bears(spot))
    }

    /// The spring who stands at `spot` stands on.
    pub(super) fn spring_at(&self, spot: Spot) -> Option<Spring> {
        let on = |s: &Spring| (s.spot.y - spot.y).abs() < SAME_HEIGHT && s.slot.contains(spot.x);
        self.sections.iter().filter_map(|s| s.spring).find(on)
    }

    /// The heights of the floors at `x` that are always there: all but the lifts' cabins.
    fn fixed_floors_at(&self, x: f32) -> impl Iterator<Item = f32> + '_ {
        self.long_floors().chain(self.platforms.iter().filter(move |p| p.span.carries(x)).map(|p| p.y))
    }

    /// The heights one can stand at at `x`. In a shaft these are all stops, as the cabin comes along.
    fn floors_at(&self, x: f32) -> impl Iterator<Item = f32> + '_ {
        self.fixed_floors_at(x).chain(self.lift_at(x).into_iter().flat_map(Lift::stops))
    }

    /// The first floor someone falling at `x` from height `from` to `to` meets, who stood at height `stood` last. In
    /// a shaft that is the cabin waiting at that height, or one coming to a stop below it; never one above, so a jump
    /// in the shaft ends where it began.
    pub(super) fn landing(&self, x: f32, from: f32, to: f32, stood: f32) -> Option<f32> {
        let cabin = self.lift_at(x).into_iter().flat_map(|l| {
            let waiting = l.waiting(stood);
            l.stops().filter(move |&y| y >= waiting)
        });
        self.fixed_floors_at(x).chain(cabin).filter(|&y| y >= from && y <= to).min_by(f32::total_cmp)
    }

    /// The floor a small step up or down from `spot`: a platform and the cabin beside it may lie half a tile apart.
    pub(super) fn step_from(&self, spot: Spot) -> Option<f32> {
        let gap = |y: f32| (y - spot.y).abs();
        self.floors_at(spot.x).filter(|&y| gap(y) <= STEP).min_by(|&a, &b| gap(a).total_cmp(&gap(b)))
    }

    /// Whether there is a floor to stand on at `spot`.
    pub(crate) fn carries(&self, spot: Spot) -> bool {
        self.floors_at(spot.x).any(|y| (y - spot.y).abs() < SAME_HEIGHT)
    }

    /// The floor under `spot`, or the one it is on; under the lowest floor that one.
    pub(crate) fn floor_under(&self, spot: Spot) -> Spot {
        let below = self.floors_at(spot.x).filter(|&y| y >= spot.y - SAME_HEIGHT).min_by(f32::total_cmp);
        Spot { y: below.unwrap_or(self.lowest_floor()), ..spot }
    }

    /// The nearest floor over the head of who stands at `spot`.
    pub(crate) fn floor_over(&self, spot: Spot) -> Option<f32> {
        self.floors_at(spot.x).filter(|&y| y < spot.y - SAME_HEIGHT).max_by(f32::total_cmp)
    }

    /// What the character standing at `spot` stands at.
    pub(crate) fn target_at(&self, spot: Spot) -> Option<Target> {
        let here = |at: Spot, slot: Span| (at.y - spot.y).abs() < SAME_HEIGHT && slot.contains(spot.x);
        let file = self.objects.iter().position(|o| here(o.spot, o.slot)).map(|k| Target::File(ObjectIx(k)));
        file.or_else(|| self.openings.iter().position(|o| here(o.spot, o.slot)).map(|k| Target::Folder(OpeningIx(k))))
    }

    /// All targets: the files, then the folders.
    pub(crate) fn targets(&self) -> impl Iterator<Item = Placed> + '_ {
        let files = self.objects.iter().map(|o| Placed { item: o.item, spot: o.spot, pos: o.pos });
        files.chain(self.openings.iter().map(|o| Placed { item: o.item, spot: o.spot, pos: o.pos }))
    }

    /// Target `target`; `None` when the level was built anew with fewer items since `target` was found.
    pub(crate) fn placed(&self, target: Target) -> Option<Placed> {
        match target {
            Target::File(ix) => self.object(ix).map(|o| Placed { item: o.item, spot: o.spot, pos: o.pos }),
            Target::Folder(OpeningIx(k)) => {
                self.openings.get(k).map(|o| Placed { item: o.item, spot: o.spot, pos: o.pos })
            }
        }
    }

    /// The target nearest to `spot`.
    pub(crate) fn nearest(&self, spot: Spot) -> Option<Placed> {
        self.targets().min_by(|a, b| a.spot.distance(spot).total_cmp(&b.spot.distance(spot)))
    }

    /// The target after (to the right) or before list row `pos` in the list's order, wherever it stands.
    pub(crate) fn target_beside(&self, pos: Row, way: Facing) -> Option<Placed> {
        match way {
            Facing::Right => self.targets().filter(|t| t.pos > pos).min_by_key(|t| t.pos),
            Facing::Left => self.targets().filter(|t| t.pos < pos).max_by_key(|t| t.pos),
        }
    }

    /// The target nearest to `spot` along the level, one storey up or down (where nothing stands on that one, on the
    /// next that has something).
    pub(crate) fn target_on_next_storey(&self, spot: Spot, climb: Climb) -> Option<Placed> {
        let here = Storey::at(spot.y);
        let that_way = |t: &Placed| match climb {
            Climb::Up => Storey::at(t.spot.y) > here,
            Climb::Down => Storey::at(t.spot.y) < here,
        };
        let away = |t: &Placed| Storey::at(t.spot.y).apart(here);
        let beside = |t: &Placed| (t.spot.x - spot.x).abs();
        let nearer = |a: &Placed, b: &Placed| away(a).cmp(&away(b)).then(beside(a).total_cmp(&beside(b)));
        self.targets().filter(that_way).min_by(nearer)
    }

    /// Object `ix`; `None` when the level was built anew with fewer objects since `ix` was found.
    pub(crate) fn object(&self, ix: ObjectIx) -> Option<&Object> {
        self.objects.get(ix.0)
    }

    /// The objects in the list's order, each as the target it is.
    pub(crate) fn objects_by_target(&self) -> impl Iterator<Item = (Target, &Object)> {
        self.objects.iter().enumerate().map(|(k, o)| (Target::File(ObjectIx(k)), o))
    }

    /// The openings in the list's order, each as the target it is.
    pub(crate) fn openings_by_target(&self) -> impl Iterator<Item = (Target, &Opening)> {
        self.openings.iter().enumerate().map(|(k, o)| (Target::Folder(OpeningIx(k)), o))
    }

    /// Whether `spot` is among the files of the fanned-out stack, at most `margin` tiles beside one of them or a
    /// storey away (`None`: no stack is fanned out).
    pub(crate) fn near_fanned(&self, spot: Spot, margin: f32) -> Option<bool> {
        let mut fanned = self.objects.iter().filter(|o| o.fanned).peekable();
        fanned.peek()?;
        let near = |o: &Object| {
            let beside = spot.x >= o.slot.x0 - margin && spot.x <= o.slot.x1 + margin;
            beside && (o.spot.y - spot.y).abs() < 1.5 * STOREY_H
        };
        Some(fanned.any(near))
    }

    /// The section at `x`; the level's start belongs to the first, its end to the last.
    fn section_at(&self, x: f32) -> SectionIx {
        let k = ((x - START) / SECTION_W).floor().max(0.0) as usize;
        SectionIx(k.min(self.sections.len().saturating_sub(1)))
    }

    /// How the sections meet at `x`, a neighbor's look reaching `reach` tiles into a section from their border.
    pub(crate) fn section_mix(&self, x: f32, reach: f32) -> SectionMix {
        let section = self.section_at(x);
        let from_left = x - (START + section.0 as f32 * SECTION_W);
        let left = section.0.checked_sub(1).map(|k| (SectionIx(k), from_left));
        let right = (section.0 + 1 < self.sections.len()).then(|| (SectionIx(section.0 + 1), SECTION_W - from_left));
        match left.into_iter().chain(right).find(|&(_, gap)| gap < reach) {
            Some((other, gap)) => SectionMix { section, other, share: 0.5 * (1.0 - gap / reach) },
            None => SectionMix { section, other: section, share: 0.0 },
        }
    }
}
