//! The flat material: plain fills and thin edges in the palette's colors (Fluent 2). Only what lies over the
//! interface, and the tab in front, casts a shadow.

use super::{Elevation, Entry, Fill, Ground, Latch, Material, Movement, Pick, Role, State, Surface};
use crate::color::SIGNAL_RED;
use crate::theme::{Palette, Tone, metrics as m, mix};
use gpui::{Background, BoxShadow, Pixels, Rgba, hsla, px};

pub struct Flat;

/// How much of the text color goes into a fill that stands out from its ground.
struct Shade {
    rest: f32,
    hovered: f32,
    pressed: f32,
}

impl Shade {
    const BUTTON: Shade = Shade { rest: 0.04, hovered: 0.08, pressed: 0.02 };
    const QUIET: Shade = Shade { rest: 0.0, hovered: 0.09, pressed: 0.05 };
    const SIDE: Shade = Shade { rest: 0.0, hovered: 0.08, pressed: 0.13 };
    const IN_ROW: Shade = Shade { rest: 0.0, hovered: 0.14, pressed: 0.14 };
    const FRAMED: Shade = Shade { rest: 0.0, hovered: 0.06, pressed: 0.12 };
    const TAB: Shade = Shade { rest: 0.0, hovered: 0.07, pressed: 0.07 };
    const PAGE: Shade = Shade { rest: 0.0, hovered: 0.04, pressed: 0.02 };
    const COLUMN: Shade = Shade { rest: 0.0, hovered: 0.05, pressed: 0.10 };
    const ROW: Shade = Shade { rest: 0.0, hovered: 0.07, pressed: 0.12 };

    /// The fill on `ground`; `None` where the ground itself shows.
    fn on(self, ground: Rgba, state: State, p: &Palette) -> Option<Rgba> {
        let share = match state {
            State::Rest => self.rest,
            State::Hovered => self.hovered,
            State::Pressed => self.pressed,
            State::Unavailable => 0.0,
        };
        (share > 0.0).then(|| mix(ground, p.text, share))
    }
}

/// The text color's share in a disabled button's fill.
const UNAVAILABLE: f32 = 0.02;
/// The text color's share in the fill of a tile, a shown page's entry and a marked row.
const TILE: f32 = 0.06;
const SHOWN_PAGE: f32 = 0.07;
const MARKED: f32 = 0.08;

/// The text color's share in the edges, from faint to strong.
const EDGE_CONTROL: f32 = 0.12;
const EDGE_FIELD: f32 = 0.15;
const EDGE_OVERLAY: f32 = 0.2;
const EDGE_CHECK: f32 = 0.35;
const EDGE_SWITCH: f32 = 0.55;

/// How far a pressed row goes on towards the text color.
const ROW_PRESS: f32 = 0.05;

impl Flat {
    fn edge(share: f32, p: &Palette) -> Rgba {
        mix(p.divider, p.text, share)
    }

    /// The accent's share in the fill of a toggle that is on.
    fn toggled(ground: Ground) -> f32 {
        match ground {
            Ground::Window | Ground::Layer | Ground::Popup => 0.18,
            // Inside a field the toggle is small and has no bar around it.
            Ground::Content => 0.25,
        }
    }

    /// The accent's share in the fill of a selected row.
    fn picked(ground: Ground) -> f32 {
        match ground {
            Ground::Window | Ground::Layer | Ground::Content => 0.20,
            // Popups are lighter in dark themes: the accent needs more of itself there.
            Ground::Popup => 0.25,
        }
    }

    fn row(ground: Ground, pick: Pick, state: State, p: &Palette) -> Option<Rgba> {
        /// What the pointer over a selected row adds to its color's share.
        const HOVERED: f32 = 1.4;
        /// A selection without the focus is this much weaker.
        const DIMMED: f32 = 0.6;
        let color = ground.color(p);
        let lift = match state {
            State::Rest | State::Unavailable => 1.0,
            State::Hovered | State::Pressed => HOVERED,
        };
        let fill = match pick {
            Pick::Unpicked => return Shade::ROW.on(color, state, p),
            Pick::Marked => return Some(mix(color, p.text, MARKED)),
            Pick::Answer => return Some(p.accent),
            Pick::Picked => mix(color, p.accent, Self::picked(ground) * lift),
            Pick::Dimmed => mix(color, p.text, Self::picked(ground) * DIMMED * lift),
        };
        Some(if state == State::Pressed { mix(fill, p.text, ROW_PRESS) } else { fill })
    }

    fn fill(role: Role, state: State, p: &Palette) -> Option<Rgba> {
        let switched = |ground: Ground, latch: Latch, off: Shade| match (latch, state) {
            (Latch::Off, _) | (Latch::On, State::Pressed) => off.on(ground.color(p), state, p),
            (Latch::On, State::Hovered) => Some(mix(ground.color(p), p.accent, Self::toggled(ground) + 0.08)),
            (Latch::On, State::Rest | State::Unavailable) => {
                Some(mix(ground.color(p), p.accent, Self::toggled(ground)))
            }
        };
        match role {
            Role::Window => Some(p.window),
            Role::Bar(ground) | Role::Panel(ground) | Role::Inlay(ground) => Some(ground.color(p)),
            Role::Tile(ground) => Some(mix(ground.color(p), p.text, TILE)),
            Role::Button(ground) => match state {
                State::Unavailable => Some(mix(ground.color(p), p.text, UNAVAILABLE)),
                State::Rest | State::Hovered | State::Pressed => Shade::BUTTON.on(ground.color(p), state, p),
            },
            Role::Opener(_) => Shade::BUTTON.on(p.layer, state, p),
            Role::PrimaryButton => Some(match state {
                State::Rest | State::Unavailable => p.accent,
                State::Hovered => mix(p.accent, p.text, 0.1),
                State::Pressed => mix(p.accent, p.content, 0.2),
            }),
            Role::CaptionButton => Shade::QUIET.on(p.window, state, p),
            Role::QuietButton(ground) => Shade::QUIET.on(ground.color(p), state, p),
            Role::SideButton(ground) => Shade::SIDE.on(ground.color(p), state, p),
            Role::RowButton(ground) => Shade::IN_ROW.on(ground.color(p), state, p),
            Role::CloseWindow => match state {
                State::Rest | State::Unavailable => None,
                State::Hovered => Some(SIGNAL_RED),
                State::Pressed => Some(Rgba { a: 0.85, ..SIGNAL_RED }),
            },
            Role::Toggle(ground, latch) => switched(ground, latch, Shade::QUIET),
            Role::FramedToggle(Latch::Off) => Shade::FRAMED.on(p.layer, state, p),
            Role::FramedToggle(Latch::On) => Some(mix(p.content, p.accent, 0.18)),
            Role::Check(Latch::Off) | Role::Switch(Latch::Off) => None,
            Role::Check(Latch::On) => Some(p.accent),
            Role::Switch(Latch::On) => Some(match state {
                State::Unavailable => mix(p.layer, p.text, 0.25),
                State::Rest | State::Hovered | State::Pressed => p.accent,
            }),
            Role::Knob | Role::Field(_) | Role::BarField(_) => Some(p.content),
            Role::Chip(latch) => {
                let base = match latch {
                    Latch::Off => p.layer,
                    Latch::On => mix(p.layer, p.accent, 0.14),
                };
                Some(Shade::FRAMED.on(base, state, p).unwrap_or(base))
            }
            Role::Tab(Latch::On) => Some(p.layer),
            Role::Tab(Latch::Off) => Shade::TAB.on(p.window, state, p),
            Role::Pill(Latch::On) => Some(p.content),
            Role::Pill(Latch::Off) => Shade::TAB.on(p.layer, state, p),
            Role::PageEntry(latch) => match (latch, state) {
                (Latch::On, State::Rest | State::Hovered | State::Unavailable) => {
                    Some(mix(p.layer, p.text, SHOWN_PAGE))
                }
                (Latch::On, State::Pressed) | (Latch::Off, _) => Shade::PAGE.on(p.layer, state, p),
            },
            Role::Row(ground, pick) => Self::row(ground, pick, state, p),
            Role::ColumnHead => Shade::COLUMN.on(p.content, state, p),
            Role::Card | Role::PointerLabel | Role::Note | Role::Tooltip | Role::Menu | Role::Dialog | Role::Sheet => {
                Some(p.popup)
            }
        }
    }

    fn edge_of(role: Role, state: State, p: &Palette) -> Option<Rgba> {
        match role {
            Role::Bar(_)
            | Role::Panel(_)
            | Role::Tile(_)
            | Role::Card
            | Role::PointerLabel
            | Role::Note
            | Role::Sheet
            | Role::Tab(Latch::On)
            | Role::Chip(Latch::Off)
            | Role::BarField(Entry::Idle) => Some(p.divider),
            Role::Button(_) | Role::Opener(Latch::Off) | Role::FramedToggle(Latch::Off) => {
                Some(Self::edge(EDGE_CONTROL, p))
            }
            Role::PrimaryButton
            | Role::Opener(Latch::On)
            | Role::FramedToggle(Latch::On)
            | Role::Check(Latch::On)
            | Role::Field(Entry::Focused)
            | Role::BarField(Entry::Focused) => Some(p.accent),
            Role::Field(Entry::Idle) => Some(Self::edge(EDGE_FIELD, p)),
            Role::Field(Entry::Invalid) | Role::BarField(Entry::Invalid) => Some(Tone::Error.color(p)),
            Role::Check(Latch::Off) => Some(Self::edge(EDGE_CHECK, p)),
            Role::Switch(latch) => Some(match (latch, state) {
                (_, State::Unavailable) => p.text_tertiary,
                (Latch::On, State::Rest | State::Hovered | State::Pressed) => p.accent,
                (Latch::Off, State::Rest | State::Hovered | State::Pressed) => Self::edge(EDGE_SWITCH, p),
            }),
            Role::Chip(Latch::On) => Some(mix(p.layer, p.accent, 0.6)),
            Role::Knob | Role::Tooltip | Role::Menu | Role::Dialog => Some(Self::edge(EDGE_OVERLAY, p)),
            Role::Window
            | Role::Inlay(_)
            | Role::QuietButton(_)
            | Role::SideButton(_)
            | Role::RowButton(_)
            | Role::CaptionButton
            | Role::CloseWindow
            | Role::Toggle(..)
            | Role::Tab(Latch::Off)
            | Role::Pill(_)
            | Role::PageEntry(_)
            | Role::Row(..)
            | Role::ColumnHead => None,
        }
    }

    /// The corners of a role that has the same everywhere; the others are shaped by their control.
    fn radius(role: Role) -> Option<Pixels> {
        match role {
            Role::Button(_)
            | Role::PrimaryButton
            | Role::QuietButton(_)
            | Role::SideButton(_)
            | Role::RowButton(_)
            | Role::Opener(_)
            | Role::Toggle(..)
            | Role::FramedToggle(_)
            | Role::Field(_)
            | Role::BarField(_)
            | Role::Pill(_)
            | Role::PageEntry(_)
            | Role::Row(..)
            | Role::ColumnHead
            | Role::PointerLabel
            | Role::Note
            | Role::Tooltip => Some(px(m::RADIUS_CONTROL as f32)),
            Role::Card | Role::Menu | Role::Dialog | Role::Sheet => Some(px(m::RADIUS_OVERLAY as f32)),
            Role::Tab(_) => Some(px(m::TAB_RADIUS as f32)),
            Role::Window
            | Role::Bar(_)
            | Role::Panel(_)
            | Role::Inlay(_)
            | Role::Tile(_)
            | Role::CaptionButton
            | Role::CloseWindow
            | Role::Check(_)
            | Role::Switch(_)
            | Role::Knob
            | Role::Chip(_) => None,
        }
    }

    /// The shadow of something at `height`: a wide soft one and a narrow one close to the edge.
    fn shadows(height: Elevation) -> Vec<BoxShadow> {
        let shadow = |drop: f32, blur: f32, spread: f32| {
            BoxShadow::new(px(0.0), px(drop), hsla(0.0, 0.0, 0.0, 0.1)).blur_radius(px(blur)).spread_radius(px(spread))
        };
        if height >= Elevation::OVERLAY {
            vec![shadow(10.0, 15.0, -3.0), shadow(4.0, 6.0, -4.0)]
        } else if height >= Elevation::CARD {
            vec![shadow(4.0, 6.0, -1.0), shadow(2.0, 4.0, -2.0)]
        } else if height >= Elevation::FRONT {
            vec![shadow(1.0, 3.0, 0.0), shadow(1.0, 2.0, -1.0)]
        } else {
            Vec::new()
        }
    }
}

impl Material for Flat {
    fn surface(&self, p: &Palette, role: Role, state: State) -> Surface {
        Surface {
            fill: Self::fill(role, state, p).map(Fill::Plain),
            edge: Self::edge_of(role, state, p),
            shadows: Self::shadows(role.elevation(state)),
            radius: Self::radius(role),
        }
    }
    fn washes(&self, _: &Palette) -> Vec<Background> {
        Vec::new()
    }

    fn gap(&self) -> f32 {
        0.0
    }

    fn movement(&self) -> Option<Movement> {
        None
    }
}
