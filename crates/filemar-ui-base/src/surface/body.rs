//! What a control is while the interface floats, before a finish gives it its shine: nothing, a calm pane, a raised
//! face, a face lit by the accent, or a cover over the interface.

use super::{Entry, Ground, Latch, Pick, Role, State};
use crate::color::SIGNAL_RED;
use crate::theme::{Palette, Tone, metrics as m, mix};
use gpui::{Pixels, Rgba, px};

/// The body of a control with its color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Body {
    /// Nothing is drawn: what lies behind shows.
    Clear,
    /// The ground everything hovers over.
    Ground(Rgba),
    /// A large calm face with content on it.
    Pane(Rgba),
    /// A control.
    Raised(Rgba),
    /// A control in the accent color, or tinted with it.
    Lit(Rgba),
    /// What lies over the interface: it must hide the text below.
    Cover(Rgba),
}

/// The accent's share in what is switched on or selected.
const TINT: f32 = 0.3;
const TINT_HOVERED: f32 = 0.4;
/// The text color's share in a face under the pointer, a pressed one, and one marked without the accent.
const HOVERED: f32 = 0.07;
const PRESSED: f32 = 0.03;
const MARKED: f32 = 0.12;
/// The text color's share in the edge of an empty check box or switch.
const EMPTY_EDGE: f32 = 0.4;
/// How much rounder the corners of menus and dialogs are than those of controls, in points.
const COVER_ROUNDER: f32 = 3.0;

impl Body {
    pub(super) fn of(role: Role, state: State, p: &Palette) -> Body {
        let raised = |color: Rgba| {
            Body::Raised(match state {
                State::Rest | State::Unavailable => color,
                State::Hovered => mix(color, p.text, HOVERED),
                State::Pressed => mix(color, p.text, PRESSED),
            })
        };
        // Lies in its ground until the pointer is over it.
        let quiet = |ground: Ground| match state {
            State::Rest | State::Unavailable => Body::Clear,
            State::Hovered | State::Pressed => raised(ground.color(p)),
        };
        let tinted =
            |color: Rgba| Body::Lit(mix(color, p.accent, if state == State::Hovered { TINT_HOVERED } else { TINT }));
        let accent = || Body::Lit(if state == State::Hovered { mix(p.accent, p.text, HOVERED) } else { p.accent });
        match role {
            Role::Window => Body::Ground(p.window),
            Role::Bar(_) | Role::Inlay(_) => Body::Clear,
            Role::Panel(ground) => Body::Pane(ground.color(p)),
            Role::Tile(ground) => Body::Pane(mix(ground.color(p), p.text, HOVERED)),
            Role::Button(_)
            | Role::Opener(_)
            | Role::FramedToggle(Latch::Off)
            | Role::Chip(Latch::Off)
            | Role::Knob => raised(p.popup),
            Role::QuietButton(Ground::Window | Ground::Layer)
            | Role::Toggle(Ground::Window | Ground::Layer, Latch::Off) => match state {
                State::Unavailable => Body::Clear,
                State::Rest | State::Hovered | State::Pressed => raised(p.popup),
            },
            Role::QuietButton(ground @ (Ground::Content | Ground::Popup))
            | Role::Toggle(ground @ (Ground::Content | Ground::Popup), Latch::Off)
            | Role::SideButton(ground)
            | Role::RowButton(ground) => quiet(ground),
            Role::CaptionButton | Role::Tab(Latch::Off) => quiet(Ground::Window),
            Role::CloseWindow => match state {
                State::Rest | State::Unavailable => Body::Clear,
                State::Hovered | State::Pressed => Body::Lit(SIGNAL_RED),
            },
            Role::Pill(Latch::Off) | Role::PageEntry(Latch::Off) => quiet(Ground::Layer),
            Role::ColumnHead => quiet(Ground::Content),
            Role::Tab(Latch::On) | Role::Pill(Latch::On) | Role::PageEntry(Latch::On) => raised(p.popup),
            Role::Toggle(_, Latch::On) | Role::FramedToggle(Latch::On) | Role::Chip(Latch::On) => tinted(p.popup),
            Role::Check(Latch::Off) | Role::Switch(Latch::Off) | Role::Field(_) | Role::BarField(_) => {
                Body::Raised(p.content)
            }
            Role::PrimaryButton | Role::Check(Latch::On) => accent(),
            Role::Switch(Latch::On) => match state {
                State::Unavailable => Body::Raised(mix(p.layer, p.text, MARKED)),
                State::Rest | State::Hovered | State::Pressed => accent(),
            },
            Role::Row(ground, pick) => match pick {
                Pick::Unpicked => quiet(ground),
                Pick::Marked | Pick::Dimmed => raised(mix(ground.color(p), p.text, MARKED)),
                Pick::Picked => tinted(ground.color(p)),
                Pick::Answer => accent(),
            },
            Role::Card | Role::PointerLabel | Role::Note | Role::Tooltip | Role::Menu | Role::Dialog | Role::Sheet => {
                Body::Cover(p.popup)
            }
        }
    }
}

/// The edge that says something about a control; `None` where the finish alone draws the edge.
pub(super) fn telling_edge(role: Role, p: &Palette) -> Option<Rgba> {
    match role {
        Role::Field(Entry::Focused) | Role::BarField(Entry::Focused) | Role::Opener(Latch::On) => Some(p.accent),
        Role::Field(Entry::Invalid) | Role::BarField(Entry::Invalid) => Some(Tone::Error.color(p)),
        Role::Check(Latch::Off) | Role::Switch(Latch::Off) => Some(mix(p.divider, p.text, EMPTY_EDGE)),
        _ => None,
    }
}

/// The corners at `rounding`; `None` where the control's own shape stays (circles, pills, the window's frame).
pub(super) fn corners(role: Role, rounding: f32) -> Option<Pixels> {
    match role {
        Role::Window
        | Role::Bar(_)
        | Role::Inlay(_)
        | Role::CaptionButton
        | Role::CloseWindow
        | Role::Check(_)
        | Role::Switch(_)
        | Role::Knob
        | Role::Chip(_) => None,
        Role::Card | Role::Menu | Role::Dialog | Role::Sheet => Some(px(rounding + COVER_ROUNDER)),
        // The small labels are too low for large corners.
        Role::Tile(_) | Role::PointerLabel | Role::Note | Role::Tooltip => {
            Some(px(rounding.min(m::RADIUS_OVERLAY as f32)))
        }
        Role::Panel(_)
        | Role::Button(_)
        | Role::PrimaryButton
        | Role::QuietButton(_)
        | Role::SideButton(_)
        | Role::RowButton(_)
        | Role::Opener(_)
        | Role::Toggle(..)
        | Role::FramedToggle(_)
        | Role::Field(_)
        | Role::BarField(_)
        | Role::Tab(_)
        | Role::Pill(_)
        | Role::PageEntry(_)
        | Role::Row(..)
        | Role::ColumnHead => Some(px(rounding)),
    }
}
