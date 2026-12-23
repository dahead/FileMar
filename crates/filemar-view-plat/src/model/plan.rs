//! Laying a level out: the files fill rows of platforms, the folders rows of openings, both in the list's order and
//! always from left to right. A section takes as many rows as the level has storeys on that side before the next
//! section starts. A platform carries one to four slots of one zone; gaps and some platforms' raised height are
//! decided by the folder's seed, so a folder always looks the same.

use super::level::{
    END, FILE_W, Level, Object, Platform, SECTION_W, SHAFT_W, START, STRETCH_W, Secret, SignPlace, Span, Zone, ZoneIx,
    ZoneSign,
};
use super::opening::{OPENING_W, Opening};
use super::spot::Spot;
use super::storey::{Direction, Storey, Storeys};
use super::zone::ZoneName;
use filemar_fs::listing::{ItemIx, Row};
use filemar_view::art::noise;

/// How many slots a platform has at least and at most, where its zone and the row leave the room.
const SLOTS_MIN: usize = 2;
const SLOTS_MAX: usize = 4;
/// The gaps between two platforms (tiles), and how often the narrow one is taken.
const GAP_NARROW: f32 = 1.0;
const GAP_WIDE: f32 = 2.0;
const NARROW_SHARE: f32 = 0.5;
/// How often a platform is raised, and how far (tiles).
const RAISED_SHARE: f32 = 0.38;
const RAISE: f32 = 0.5;
/// How many openings a tunnel has in a section.
const OPENINGS: usize = (STRETCH_W / OPENING_W) as usize;

/// What an entry is placed as.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EntryKind {
    /// A folder (or a link to one): an opening in a tunnel.
    Folder,
    /// A file, or a stack of related files, in a slot on a platform.
    File {
        /// The files it stands for: 1, or more for a stack.
        count: u32,
        /// One of the files of a stack that is fanned out.
        fanned: bool,
    },
}

/// An item to place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub item: ItemIx,
    /// Its row in the list's order (over all parts; a stack: of its first file).
    pub pos: Row,
    pub hidden: bool,
    pub zone: ZoneName,
    pub kind: EntryKind,
}

/// How the items of a level are arranged: in how many storeys, and which way they fill them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Arrangement {
    pub storeys: Storeys,
    pub direction: Direction,
}

/// What is decided by the folder's seed for a platform.
#[derive(Clone, Copy)]
enum Choice {
    Gap,
    Slots,
    Raise,
}

/// A file (or stack) to place in a slot.
#[derive(Clone, Copy)]
struct Slotted {
    item: ItemIx,
    pos: Row,
    hidden: bool,
    count: u32,
    fanned: bool,
}

/// The neighboring files of one zone, from the first to the last.
struct Group {
    name: ZoneName,
    files: Vec<Slotted>,
}

/// A platform before it has its place in the level: where it starts in its row, and its files.
struct Deck {
    x: f32,
    zone: ZoneIx,
    raised: bool,
    files: Vec<Slotted>,
}

/// The platforms of one storey in one section.
#[derive(Default)]
struct DeckRow(Vec<Deck>);

impl DeckRow {
    /// Where its last platform ends.
    fn end(&self) -> f32 {
        self.0.last().map_or(0.0, |d| d.x + d.files.len() as f32 * FILE_W)
    }
}

impl Arrangement {
    /// Lays out `entries` in their order, the choices left open decided by `seed`.
    pub(crate) fn level(self, entries: &[Entry], seed: u32) -> Level {
        let mut groups: Vec<Group> = Vec::new();
        let mut folders: Vec<&Entry> = Vec::new();
        for e in entries {
            let (count, fanned) = match e.kind {
                EntryKind::Folder => {
                    folders.push(e);
                    continue;
                }
                EntryKind::File { count, fanned } => (count, fanned),
            };
            let file = Slotted { item: e.item, pos: e.pos, hidden: e.hidden, count, fanned };
            match groups.last_mut() {
                Some(group) if group.name == e.zone => group.files.push(file),
                _ => groups.push(Group { name: e.zone, files: vec![file] }),
            }
        }
        let rows = deck_rows(&groups, seed);
        let shares = self.storeys.shared(folders.len().div_ceil(OPENINGS), rows.len());
        let mut level = Level {
            width: START + shares.sections as f32 * SECTION_W + END,
            tunnels: shares.tunnels,
            sections: shares.sections,
            zones: groups.iter().map(|g| Zone { name: g.name, pos: g.files[0].pos }).collect(),
            ..Level::default()
        };
        for (section, rows) in rows.chunks(shares.above).enumerate() {
            // The zones that have their sign in this section.
            let mut signed = None;
            for (k, row) in rows.iter().enumerate() {
                let storey = Storey::above(self.direction.storey_of(k, rows.len()));
                for deck in &row.0 {
                    place_deck(&mut level, deck, storey, stretch_start(section));
                    if signed.replace(deck.zone) != Some(deck.zone) {
                        sign_deck(&mut level, deck.zone);
                    }
                }
            }
        }
        let mut last = ZoneName::None;
        for (section, folders) in folders.chunks(OPENINGS * shares.tunnels.max(1)).enumerate() {
            let rows = folders.len().div_ceil(OPENINGS);
            for (k, row) in folders.chunks(OPENINGS).enumerate() {
                let floor = Storey::below(1 + self.direction.storey_of(k, rows)).floor();
                for (n, folder) in row.iter().enumerate() {
                    let margin = (STRETCH_W - OPENINGS as f32 * OPENING_W) / 2.0;
                    let x0 = stretch_start(section) + margin + n as f32 * OPENING_W;
                    let slot = Span { x0, x1: x0 + OPENING_W };
                    let spot = Spot { x: f32::midpoint(slot.x0, slot.x1), y: floor };
                    let Entry { item, hidden, pos, zone, .. } = **folder;
                    level.openings.push(Opening { item, hidden, slot, spot, pos });
                    if zone.has_sign() && (zone != last || n == 0) {
                        level.signs.push(ZoneSign { name: zone, place: SignPlace::FloorEdge, span: slot, floor });
                    }
                    last = zone;
                }
            }
        }
        level
    }
}

/// Where the items of section `section` start, right of its lift shaft.
fn stretch_start(section: usize) -> f32 {
    START + section as f32 * SECTION_W + SHAFT_W
}

/// Shares the files of `groups` out to platforms, row by row.
fn deck_rows(groups: &[Group], seed: u32) -> Vec<DeckRow> {
    let mut rows: Vec<DeckRow> = Vec::new();
    let mut row = DeckRow::default();
    let mut made = 0;
    for (k, group) in groups.iter().enumerate() {
        let mut files = &group.files[..];
        while !files.is_empty() {
            let chance = |choice: Choice| noise(made, choice as usize, seed);
            let gap = match row.0.is_empty() {
                true => 0.0,
                false if chance(Choice::Gap) < NARROW_SHARE => GAP_NARROW,
                false => GAP_WIDE,
            };
            let x = row.end() + gap;
            let room = ((STRETCH_W - x) / FILE_W).max(0.0) as usize;
            if room == 0 {
                rows.push(std::mem::take(&mut row));
                continue;
            }
            let wanted = SLOTS_MIN + (chance(Choice::Slots) * (SLOTS_MAX - SLOTS_MIN + 1) as f32) as usize;
            let mut slots = wanted.min(SLOTS_MAX).min(room).min(files.len());
            // A single file left over comes along where it fits.
            if files.len() == slots + 1 && slots < room.min(SLOTS_MAX) {
                slots += 1;
            }
            let (here, rest) = files.split_at(slots);
            let raised = chance(Choice::Raise) < RAISED_SHARE;
            row.0.push(Deck { x, zone: ZoneIx(k), raised, files: here.to_vec() });
            files = rest;
            made += 1;
        }
    }
    if !row.0.is_empty() {
        rows.push(row);
    }
    rows
}

/// Puts `deck` into `level` on `storey`, its row starting at `x`; the ground is never raised.
fn place_deck(level: &mut Level, deck: &Deck, storey: Storey, x: f32) {
    let x0 = x + deck.x;
    let raise = if deck.raised && storey > Storey::GROUND { RAISE } else { 0.0 };
    let y = storey.floor() - raise;
    let span = Span { x0, x1: x0 + deck.files.len() as f32 * FILE_W };
    level.platforms.push(Platform { span, y, storey, zone: deck.zone, first: deck.files[0].item });
    let mut secret: Option<Secret> = None;
    for (k, file) in deck.files.iter().enumerate() {
        let x0 = span.x0 + k as f32 * FILE_W;
        let slot = Span { x0, x1: x0 + FILE_W };
        let spot = Spot { x: f32::midpoint(slot.x0, slot.x1), y };
        let Slotted { item, pos, hidden, count, fanned } = *file;
        level.objects.push(Object { item, hidden, spot, slot, pos, count, fanned });
        secret = match (hidden, secret) {
            (true, Some(s)) => Some(Secret { span: Span { x1: slot.x1, ..s.span }, ..s }),
            (true, None) => Some(Secret { span: slot, floor: y }),
            (false, done) => {
                level.secrets.extend(done);
                None
            }
        };
    }
    level.secrets.extend(secret);
}

/// Hangs the sign of `zone` over the platform placed last.
fn sign_deck(level: &mut Level, zone: ZoneIx) {
    let name = level.zones[zone.place()].name;
    if let Some(p) = level.platforms.last().filter(|_| name.has_sign()) {
        level.signs.push(ZoneSign { name, place: SignPlace::OverFiles, span: p.span, floor: p.y });
    }
}
