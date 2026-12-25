//! The Aqua look, after Mac OS X 10.5 Leopard: one light from above, metal in the window's bars, glass with a hard
//! step in the middle in the content, a line of light below every control, engraved text, and panes in front of
//! sheets of light. The grays are those measured in Leopard; they give the lightness, the theme gives hue and
//! strength. Dark themes have steps of their own, built the same way.

use super::{ItemForm, ItemSkin, ItemStanding, Look, Part, Rounding, Sizes, Stage, State, Surface};
use crate::color::{Oklch, RgbaExt as _, hex, hex_alpha};
use crate::geom::V2;
use crate::theme::{Palette, mix};
use filemar_core::settings::SeeThrough;
use gpui::{Bands, BoxShadow, Hsla, Rgba, Sky, linear_color_stop, px};
use std::cell::RefCell;
use std::collections::HashMap;

/// No fill.
const CLEAR: Rgba = hex_alpha(0, 0.0);
const WHITE: Rgba = hex(0xFFFFFF);
const BLACK: Rgba = hex(0x000000);
/// Corners of metal and square glass controls.
const CONTROL_RADIUS: f32 = 4.5;
/// Corners that make any control fully round.
const ROUND: f32 = 100.0;
/// Corners of panes and of tabs.
const PANE_RADIUS: f32 = 6.0;
/// Corners of dialogs and popups.
const WINDOW_RADIUS: f32 = 6.0;
/// Corners of a selected icon cell.
const CELL_RADIUS: f32 = 8.0;
/// Space around and between the panes.
const PANE_GAP: f32 = 10.0;
/// Height of the metal buttons in the bars.
const TOOL_BUTTON: f32 = 26.0;
/// Where the hard step of glass lies.
const GLASS_STEP: f32 = 0.5;
/// The gray in the middle of the frame, in light and in dark themes.
const METAL_MIDDLE: (u32, u32) = (0xADADAD, 0x4A4D53);
/// The least contrast of text, and of quiet text, on that metal.
const TEXT_CONTRAST: f32 = 6.0;
const QUIET_CONTRAST: f32 = 4.5;
/// The strength of color Leopard's blue is measured against: an accent this strong gives its steps exactly.
const FULL_CHROMA: f32 = 0.165;
/// A theme's surfaces give metal their hue from this strength on; below, the measured gray stays as it is.
const TINTED_FROM: f32 = 0.012;

/// The looks made so far, by the theme's colors, the see-through and the window's activity. Palettes are handed out
/// as `&'static`, so each combination is made once and kept; there are few of them.
type Made = HashMap<(usize, SeeThrough, bool), &'static Palette>;

thread_local! {
    static MADE: RefCell<Made> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy)]
pub struct Aqua {
    see_through: SeeThrough,
    /// An inactive window loses its color.
    window_active: bool,
}

/// Lightness, strength (of the accent's own) and turn of the hue in degrees of a step of colored glass.
type Step = (f32, f32, f32);

impl Aqua {
    pub fn new(see_through: SeeThrough, window_active: bool) -> Aqua {
        Aqua { see_through, window_active }
    }

    /// `colors` drawn in this look.
    pub fn palette(self, colors: &'static Palette) -> &'static Palette {
        let key = (std::ptr::from_ref(colors).addr(), self.see_through, self.window_active);
        MADE.with_borrow_mut(|made| {
            *made.entry(key).or_insert_with(|| {
                let look: &'static Aqua = Box::leak(Box::new(self));
                let accent = Oklch::of(colors.accent);
                let accent = Oklch { chroma: accent.chroma * if self.window_active { 1.0 } else { 0.08 }, ..accent };
                // The bars' metal in the middle: what is written there must stay legible in every theme.
                let metal = Self::gray(colors, colors.window, METAL_MIDDLE.0, METAL_MIDDLE.1);
                let text = colors.text.legible_on(metal, TEXT_CONTRAST);
                Box::leak(Box::new(Palette {
                    look,
                    text,
                    accent: accent.to_rgba(),
                    // Metal is darker than the flat bars: quiet text moves towards the text.
                    text_secondary: mix(colors.text_secondary, text, 0.45).legible_on(metal, QUIET_CONTRAST),
                    text_tertiary: mix(colors.text_tertiary, text, 0.35),
                    ..*colors
                }))
            })
        })
    }

    /// The measured gray `day` (`night` in dark themes) in the hue of `ground`.
    fn gray(p: &Palette, ground: Rgba, day: u32, night: u32) -> Rgba {
        let gray = Oklch::of(hex(p.brightness.dark_or(night, day)));
        let tint = Oklch::of(ground);
        if tint.chroma < TINTED_FROM {
            return gray.to_rgba();
        }
        Oklch { lightness: gray.lightness, ..tint }.to_rgba()
    }

    /// Metal: grays evenly from top to bottom; an inactive window's is flatter and lighter.
    fn metal(&self, p: &Palette, day: &[u32], night: &[u32]) -> Bands {
        let last = (day.len() - 1).max(1) as f32;
        let stops = day.iter().zip(night).enumerate().map(|(i, (&day, &night))| {
            let color = Self::gray(p, p.window, day, night);
            let color = if self.window_active { color } else { mix(color, p.window, 0.45) };
            linear_color_stop(color, i as f32 / last)
        });
        Bands::new(stops.collect()).unwrap_or_else(|| Bands::with_step([p.window.into(); 2], 1.0, [p.window.into(); 2]))
    }

    /// Clear glass, its four grays from the top.
    fn glass(p: &Palette, day: [u32; 4], night: [u32; 4]) -> Bands {
        let at = |i: usize| Hsla::from(Self::gray(p, p.layer, day[i], night[i]));
        Bands::with_step([at(0), at(1)], GLASS_STEP, [at(2), at(3)])
    }

    /// The accent color at `step`.
    fn accent(p: &Palette, (lightness, strength, turn): Step) -> Rgba {
        let accent = Oklch::of(p.accent);
        let share = (accent.chroma / FULL_CHROMA).min(1.15);
        Oklch { lightness, chroma: strength * share, hue: accent.hue + turn.to_radians() }.to_rgba()
    }

    /// Glass in the accent color, its four steps from the top.
    fn colored_glass(p: &Palette, day: [Step; 4], night: [Step; 4]) -> Bands {
        let steps = p.brightness.dark_or(night, day);
        let at = |i: usize| Hsla::from(Self::accent(p, steps[i]));
        Bands::with_step([at(0), at(1)], GLASS_STEP, [at(2), at(3)])
    }

    /// Clear glass at rest.
    fn clear_glass(p: &Palette, state: State) -> Bands {
        match state {
            State::Hovered | State::ChosenHovered => {
                Self::glass(p, [0xFFFFFF, 0xF9F9F9, 0xEDEDED, 0xFFFFFF], [0x8F949C, 0x747881, 0x61656D, 0x898E97])
            }
            State::Disabled => {
                Self::glass(p, [0xF0F0F0, 0xE7E7E7, 0xE1E1E1, 0xF0F0F0], [0x50545A, 0x474A50, 0x404349, 0x4D5157])
            }
            State::Rest | State::Pressed | State::Chosen | State::Focused => {
                Self::glass(p, [0xFFFFFF, 0xEFEEEF, 0xE1E1E1, 0xFFFFFF], [0x7C8189, 0x62666E, 0x51555C, 0x767B84])
            }
        }
    }

    /// Glass switched on, of the default button, or pressed.
    fn lit_glass(p: &Palette, state: State) -> Bands {
        match state {
            State::Pressed => Self::colored_glass(
                p,
                [(0.62, 0.12, 0.0), (0.60, 0.13, 0.0), (0.53, 0.15, 0.0), (0.80, 0.10, 0.0)],
                [(0.40, 0.10, 0.0), (0.42, 0.12, 0.0), (0.36, 0.12, 0.0), (0.55, 0.12, 0.0)],
            ),
            State::Hovered | State::ChosenHovered => Self::colored_glass(
                p,
                [(0.94, 0.035, 0.0), (0.87, 0.066, 0.0), (0.80, 0.10, 0.0), (0.985, 0.03, -40.0)],
                [(0.79, 0.08, 0.0), (0.66, 0.13, 0.0), (0.56, 0.15, 0.0), (0.76, 0.12, -20.0)],
            ),
            State::Rest | State::Chosen | State::Focused | State::Disabled => Self::colored_glass(
                p,
                [(0.91, 0.045, 0.0), (0.83, 0.076, 0.0), (0.755, 0.112, 0.0), (0.975, 0.04, -40.0)],
                [(0.74, 0.085, 0.0), (0.60, 0.13, 0.0), (0.50, 0.15, 0.0), (0.70, 0.12, -20.0)],
            ),
        }
    }

    /// The outline of colored glass.
    fn lit_line(p: &Palette) -> Rgba {
        Self::accent(p, p.brightness.dark_or((0.17, 0.06, 0.0), (0.30, 0.15, 18.0)))
    }

    /// Text on colored glass.
    fn lit_ink(p: &Palette, state: State) -> Rgba {
        if state == State::Pressed { WHITE } else { p.brightness.dark_or(WHITE, hex(0x0A0F16)) }
    }

    /// The line of light or shade that engraves text into the surfaces of `p`.
    fn engraving(p: &Palette) -> Rgba {
        p.brightness.dark_or(alpha(BLACK, 0.55), alpha(WHITE, 0.55))
    }

    /// The line of light below a control on metal.
    fn light_below_metal(p: &Palette) -> BoxShadow {
        line_below(alpha(WHITE, p.brightness.dark_or(0.14, 0.45)))
    }

    /// The gray that a glass control throws straight below itself.
    fn shade_below_glass(p: &Palette) -> BoxShadow {
        line_below(p.brightness.dark_or(alpha(WHITE, 0.12), alpha(BLACK, 0.22)))
    }

    /// A control of glass in the content; `lit`: in the accent color.
    fn glass_control(p: &Palette, state: State, lit: bool, radius: f32) -> Surface {
        let pressed = state == State::Pressed;
        let glass = if lit || pressed { Self::lit_glass(p, state) } else { Self::clear_glass(p, state) };
        let line = match state {
            _ if lit || pressed => Self::lit_line(p),
            State::Disabled => Self::gray(p, p.layer, 0x999999, 0x2A2C30),
            _ => Self::gray(p, p.layer, 0x565656, 0x0C0D0F),
        };
        let ink = match state {
            _ if lit || pressed => Self::lit_ink(p, state),
            State::Disabled => p.text_tertiary,
            _ => p.text,
        };
        let engraving = if pressed { alpha(BLACK, 0.45) } else { p.brightness.dark_or(alpha(BLACK, 0.45), CLEAR) };
        let control = Surface::filled(glass)
            .bordered(line)
            .rounded(radius)
            .inked(ink)
            .engraved(engraving)
            .shaded([Self::shade_below_glass(p)]);
        if state == State::Focused { control.shaded(focus_ring(p)) } else { control }
    }

    /// A control of metal in the bars. Its outline is drawn inside, so it takes no room.
    fn metal_control(&self, p: &Palette, state: State) -> Surface {
        const LINE: (u32, u32) = (0x4B4B4B, 0x0D0E10);
        let line = Self::gray(p, p.window, LINE.0, LINE.1);
        let base = |fill: Bands| Surface::filled(fill).rounded(CONTROL_RADIUS).shaded([Self::light_below_metal(p)]);
        let rest: ([u32; 5], [u32; 5]) =
            ([0xFEFEFE, 0xF0F0F0, 0xD6D6D6, 0xBCBCBC, 0xA9A9A9], [0x7E828A, 0x6D7178, 0x575B62, 0x484B51, 0x3E4146]);
        match state {
            State::Rest | State::Focused => {
                base(self.metal(p, &rest.0, &rest.1)).engraved(Self::engraving(p)).shaded([ring(line, 1.0)])
            }
            State::Hovered => base(self.metal(
                p,
                &[0xFFFFFF, 0xFBFBFB, 0xE6E6E6, 0xCECECE, 0xBBBBBB],
                &[0x91959D, 0x80848C, 0x696D75, 0x595C63, 0x4D5056],
            ))
            .engraved(Self::engraving(p))
            .shaded([ring(line, 1.0)]),
            State::Pressed => base(self.metal(p, &[0x8F8F8F, 0xA8A8A8, 0xB9B9B9], &[0x25272A, 0x33363A, 0x3F4247]))
                .engraved(Self::engraving(p))
                .shaded([hollow(1.0, 3.0, 0.5), ring(line, 1.0)]),
            State::Chosen | State::ChosenHovered => {
                let lift = if state == State::ChosenHovered { 0x0A0A0A } else { 0 };
                let ink = p.brightness.dark_or(Self::accent(p, (0.83, 0.10, 0.0)), WHITE);
                base(self.metal(
                    p,
                    &[0x212121 + lift, 0x363636 + lift, 0x404040 + lift, 0x474747 + lift],
                    &[0x08090A + lift, 0x14161A + lift, 0x1D2024 + lift, 0x24272C + lift],
                ))
                .inked(ink)
                .engraved(alpha(BLACK, 0.8))
                .shaded([hollow(1.0, 4.0, 0.75), ring(line, 1.0)])
            }
            State::Disabled => {
                let half = |colors: [u32; 5]| [colors[1], colors[2], colors[2], colors[3], colors[3]];
                base(self.metal(p, &half(rest.0), &half(rest.1)))
                    .inked(alpha(p.text, 0.42))
                    .engraved(CLEAR)
                    .shaded([ring(alpha(line, 0.45), 1.0)])
            }
        }
    }

    /// A sunk field.
    fn sunk(p: &Palette, state: State, on_metal: bool) -> Surface {
        let line = if on_metal { p.window } else { p.layer };
        let field = Surface::filled(p.content)
            .bordered(Self::gray(p, line, if on_metal { 0x5F5F5F } else { 0x8C8C8C }, 0x0B0C0E))
            .rounded(CONTROL_RADIUS)
            .inked(p.text)
            .engraved(CLEAR)
            .shaded([
                hollow(1.0, 2.0, p.brightness.dark_or(0.8, 0.30)),
                hollow(2.0, 4.0, p.brightness.dark_or(0.4, 0.10)),
            ]);
        let field = if on_metal { field.shaded([Self::light_below_metal(p)]) } else { field };
        if state == State::Focused { field.shaded(focus_ring(p)) } else { field }
    }

    /// A pane in front of the stage; `opacity` is what the see-through leaves of it.
    fn pane(p: &Palette, color: Rgba, opacity: f32) -> Surface {
        let shade = p.brightness.dark_or(0.80, 0.46);
        Surface::filled(alpha(color, opacity)).bordered(CLEAR).rounded(PANE_RADIUS).engraved(CLEAR).shaded([
            shadow(0.0, 0.0, 1.0, 0.38),
            shadow(12.0, 26.0, 0.0, shade * 0.8),
            shadow(3.0, 7.0, 0.0, shade * 0.55),
            inner(1.0, 0.0, 0.0, alpha(WHITE, p.brightness.dark_or(0.18, 0.85))),
        ])
    }

    /// A row of the list or of the navigation pane that is selected.
    fn selected_row(&self, p: &Palette, touched: bool) -> Rgba {
        let step = p.brightness.dark_or((0.50, 0.145, 0.0), (0.58, 0.165, 4.0));
        Self::accent(p, (step.0 + if touched { 0.04 } else { 0.0 }, step.1, step.2))
    }
}

fn alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a, ..c }
}

/// A shadow outside, `y` below, `blur` soft and `spread` wider.
fn shadow(y: f32, blur: f32, spread: f32, strength: f32) -> BoxShadow {
    BoxShadow::new(px(0.0), px(y), alpha(BLACK, strength).into()).blur_radius(px(blur)).spread_radius(px(spread))
}

/// A sharp line of 1 pixel straight below.
fn line_below(color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.0), px(1.0), color.into())
}

/// Light or shade inside, from the top edge.
fn inner(y: f32, blur: f32, spread: f32, color: Rgba) -> BoxShadow {
    BoxShadow::new(px(0.0), px(y), color.into()).blur_radius(px(blur)).spread_radius(px(spread)).inset()
}

/// The shade inside something hollow.
fn hollow(y: f32, blur: f32, strength: f32) -> BoxShadow {
    inner(y, blur, 0.0, alpha(BLACK, strength))
}

/// An outline inside the edge.
fn ring(color: Rgba, width: f32) -> BoxShadow {
    inner(0.0, 0.0, width, color)
}

/// The soft ring around what has the keyboard.
fn focus_ring(p: &Palette) -> [BoxShadow; 2] {
    let around = |spread: f32, strength: f32| {
        BoxShadow::new(px(0.0), px(0.0), alpha(p.accent, strength).into()).spread_radius(px(spread))
    };
    [around(3.0, 0.45), around(1.0, 0.9)]
}

impl Look for Aqua {
    fn surface(&self, part: Part, state: State, p: &Palette) -> Surface {
        let chosen = matches!(state, State::Chosen | State::ChosenHovered);
        let night = |dark: f32, light: f32| p.brightness.dark_or(dark, light);
        match part {
            Part::TabStrip => Surface::filled(self.metal(p, &[0xA9A9A9, 0x8C8C8C], &[0x35373B, 0x26282C]))
                .engraved(p.brightness.dark_or(alpha(BLACK, 0.55), alpha(WHITE, 0.35)))
                .shaded([
                    inner(1.0, 0.0, 0.0, Self::gray(p, p.window, 0xDCDCDC, 0x7B7F86)),
                    inner(-1.0, 0.0, 0.0, Self::gray(p, p.window, 0x404040, 0x08090A)),
                ]),
            Part::Frame => Surface::filled(self.metal(p, &[0xC5C5C5, 0x969696], &[0x54575D, 0x2D2F33]))
                .engraved(Self::engraving(p))
                .shaded([
                    shadow(3.0, 9.0, 0.0, 0.35),
                    inner(-1.0, 0.0, 0.0, Self::gray(p, p.window, 0x404040, 0x08090A)),
                ]),
            // The bars are one piece of metal, that of the frame.
            Part::Bar => Surface::filled(CLEAR).bordered(CLEAR).engraved(Self::engraving(p)),
            // The status stands on the floor in front of the panes.
            Part::StatusBar => Surface::filled(CLEAR).bordered(CLEAR).inked(p.text).engraved(Self::engraving(p)),
            Part::Sidebar => {
                // Leopard's pale blue, for themes without a color of their own.
                let ground = Self::gray(p, p.layer, 0xD6DDE5, 0x2B3139);
                Self::pane(p, ground, 1.0 - self.see_through.share() * 1.35)
            }
            Part::Files => Self::pane(p, p.content, 1.0 - self.see_through.share() * 0.55),
            Part::SideColumn => {
                Self::pane(p, Self::gray(p, p.layer, 0xE8E8E8, 0x34373D), 1.0 - self.see_through.share() * 0.8)
            }
            Part::Reflection => {
                let mirrored = |strength: f32| Hsla::from(alpha(p.content, strength * night(0.5, 0.45)));
                Surface::filled(Bands::with_step([mirrored(1.0), mirrored(0.35)], 0.5, [mirrored(0.35), mirrored(0.0)]))
                    .rounded_above(PANE_RADIUS)
            }
            Part::Shelf => Surface::filled(CLEAR),
            Part::Tab if chosen => Surface::filled(self.metal(p, &[0xDEDEDE, 0xC5C5C5], &[0x6B6F76, 0x54575D]))
                .bordered(Self::gray(p, p.window, 0x404040, 0x08090A))
                .rounded_above(PANE_RADIUS)
                .engraved(Self::engraving(p))
                .shaded([inner(1.0, 0.0, 0.0, alpha(WHITE, night(0.25, 1.0)))]),
            Part::Tab | Part::StripButton => match state {
                State::Hovered | State::Pressed | State::ChosenHovered => {
                    Surface::filled(alpha(WHITE, night(0.08, 0.22))).rounded(PANE_RADIUS).engraved(Self::engraving(p))
                }
                State::Rest | State::Chosen | State::Focused | State::Disabled => {
                    Surface::filled(CLEAR).engraved(Self::engraving(p))
                }
            },
            Part::ToolButton => self.metal_control(p, state),
            Part::BarField => Self::sunk(p, state, true),
            Part::Strip => Surface::filled(self.metal(p, &[0xC5C5C5, 0x969696], &[0x54575D, 0x2D2F33]))
                .bordered(Self::gray(p, p.window, 0x404040, 0x08090A))
                .engraved(Self::engraving(p))
                .shaded([inner(1.0, 0.0, 0.0, alpha(WHITE, night(0.2, 0.6)))]),
            Part::Pill if chosen => self.metal_control(p, State::Rest),
            Part::Pill => self.surface(Part::Tab, state, p),
            Part::MenuEntry => {
                let ground = self.selected_row(p, false);
                Surface::filled(ground).inked(ground.text_on())
            }
            Part::Chip => {
                let chip = self.metal_control(p, state);
                chip.rounded(ROUND)
            }
            Part::Button => Self::glass_control(p, state, false, ROUND),
            Part::PrimaryButton => Self::glass_control(p, state, true, ROUND),
            Part::DropDown => Self::glass_control(p, state, false, CONTROL_RADIUS),
            Part::IconButton => Self::glass_control(p, state, chosen, CONTROL_RADIUS),
            Part::CheckMark | Part::Switch => {
                let mark =
                    Self::glass_control(p, state, chosen, if part == Part::Switch { ROUND } else { CONTROL_RADIUS });
                match (part, chosen) {
                    // The knob of a switch is a ball of its own.
                    (Part::Switch, true) => mark.marked(Self::gray(p, p.layer, 0xFDFDFD, 0xE4E8EE)),
                    (Part::Switch, false) => mark.marked(Self::gray(p, p.layer, 0x8A8A8A, 0xB4B9C2)),
                    _ => mark,
                }
            }
            Part::Knob => {
                Self::glass_control(p, State::Chosen, true, ROUND).marked(CLEAR).shaded([shadow(1.0, 2.0, 0.0, 0.4)])
            }
            Part::Groove => {
                let at = |day, night| Self::gray(p, p.layer, day, night).into();
                Surface::filled(Bands::with_step(
                    [at(0x5D5D5D, 0x050607), at(0x8E8E8E, 0x17191B)],
                    0.35,
                    [at(0x8E8E8E, 0x17191B), at(0xA8A8A8, 0x2B2E32)],
                ))
                .shaded([Self::shade_below_glass(p)])
            }
            Part::GrooveFilled => Surface::filled(alpha(Self::accent(p, (0.62, 0.14, 0.0)), 0.75)),
            Part::ProgressTrack => Self::glass_control(p, State::Rest, false, 0.0)
                .shaded([ring(Self::gray(p, p.layer, 0x9A9A9A, 0x0C0D0F), 1.0)]),
            Part::ProgressDone => {
                Self::glass_control(p, State::Chosen, true, 0.0).shaded([ring(Self::lit_line(p), 1.0)])
            }
            Part::Field => Self::sunk(p, state, false),
            Part::Group => Surface::filled(alpha(Self::gray(p, p.layer, 0xE1E1E1, 0x2B2E33), 0.7))
                .bordered(alpha(BLACK, night(0.5, 0.18)))
                .rounded(CONTROL_RADIUS)
                .shaded([hollow(1.0, 2.0, night(0.4, 0.14)), line_below(alpha(WHITE, night(0.08, 0.7)))]),
            Part::SideEntry if chosen => {
                let steps = p.brightness.dark_or(((0.58, 0.12), (0.42, 0.13)), ((0.66, 0.11), (0.46, 0.14)));
                let at = |(lightness, strength)| Hsla::from(Self::accent(p, (lightness, strength, 0.0)));
                let middle = at(((steps.0.0 + steps.1.0) / 2.0, (steps.0.1 + steps.1.1) / 2.0));
                Surface::filled(Bands::with_step([at(steps.0), middle], GLASS_STEP, [middle, at(steps.1)]))
                    .rounded(CONTROL_RADIUS)
                    .inked(WHITE)
                    .engraved(alpha(BLACK, 0.45))
                    .shaded([inner(1.0, 0.0, 0.0, alpha(WHITE, 0.25))])
            }
            Part::SideEntry => match state {
                State::Hovered | State::Pressed => Surface::filled(alpha(p.text, 0.08)).rounded(CONTROL_RADIUS),
                State::Rest | State::Chosen | State::ChosenHovered | State::Focused | State::Disabled => {
                    Surface::filled(CLEAR)
                }
            },
            Part::PageEntry => self.surface(Part::SideEntry, state, p).marked(CLEAR),
            Part::Popup => Surface::filled(alpha(p.popup, 0.97))
                .bordered(alpha(BLACK, night(0.7, 0.28)))
                .rounded(WINDOW_RADIUS)
                .engraved(CLEAR)
                .shaded([
                    shadow(8.0, 20.0, 0.0, night(0.6, 0.34)),
                    inner(1.0, 0.0, 0.0, alpha(WHITE, night(0.12, 0.9))),
                ]),
            Part::Dialog => Surface::filled(Self::gray(p, p.popup, 0xE8E8E8, 0x34373D))
                .bordered(alpha(BLACK, night(0.8, 0.45)))
                .rounded(WINDOW_RADIUS)
                .engraved(CLEAR)
                .shaded([shadow(16.0, 36.0, 0.0, 0.58), inner(1.0, 0.0, 0.0, alpha(WHITE, night(0.18, 0.9)))]),
            Part::ColumnHead if chosen => {
                let head = Self::colored_glass(
                    p,
                    [(0.87, 0.04, 0.0), (0.69, 0.115, 0.0), (0.72, 0.11, 0.0), (0.90, 0.07, 0.0)],
                    [(0.62, 0.08, 0.0), (0.48, 0.11, 0.0), (0.43, 0.12, 0.0), (0.57, 0.11, 0.0)],
                );
                Surface::filled(head)
                    .bordered(Self::gray(p, p.layer, 0xB3B3B3, 0x0A0B0C))
                    .inked(Self::lit_ink(p, State::Chosen))
            }
            Part::ColumnHead => {
                let head = match state {
                    State::Pressed => Self::glass(
                        p,
                        [0xD8D8D8, 0xC4C4C4, 0xBBBBBB, 0xDCDCDC],
                        [0x3E4146, 0x33363A, 0x2C2F33, 0x3A3D42],
                    ),
                    State::Hovered => Self::clear_glass(p, State::Hovered),
                    State::Rest | State::Chosen | State::ChosenHovered | State::Focused | State::Disabled => {
                        Self::glass(
                            p,
                            [0xFFFFFF, 0xE8E8E8, 0xDEDEDE, 0xFFFFFF],
                            [0x5A5E65, 0x484B51, 0x3E4146, 0x51555B],
                        )
                    }
                };
                Surface::filled(head).bordered(Self::gray(p, p.layer, 0xB3B3B3, 0x0A0B0C)).inked(p.text)
            }
        }
    }

    fn item(&self, form: ItemForm, standing: ItemStanding, p: &Palette) -> ItemSkin {
        let touched = standing.touched || standing.pressed;
        let row = if standing.idle {
            Self::gray(p, p.layer, if touched { 0x9A9A9A } else { 0x8B929C }, if touched { 0x656A73 } else { 0x585D66 })
        } else {
            self.selected_row(p, touched)
        };
        let row = if standing.pressed { mix(row, BLACK, 0.08) } else { row };
        let hint = alpha(p.text, if standing.pressed { 0.11 } else { 0.06 });
        let on_row = row.text_on();
        match (form, standing.chosen) {
            (ItemForm::Row, true) => ItemSkin {
                ground: Some(Surface::filled(row).rounded(0.0)),
                under: row,
                ink: on_row,
                quiet_ink: alpha(on_row, 0.88),
                plate: None,
                focus_line: None,
            },
            // Leopard's Finder: a gray plate around the icon, the color behind the name alone.
            (ItemForm::Cell, true) => ItemSkin {
                ground: Some(
                    Surface::filled(alpha(hex(0x808080), if touched { 0.30 } else { 0.22 })).rounded(CELL_RADIUS),
                ),
                under: mix(p.content, hex(0x808080), 0.22),
                ink: on_row,
                quiet_ink: p.text_secondary,
                plate: Some(row),
                focus_line: None,
            },
            (form, false) => ItemSkin {
                ground: touched
                    .then(|| Surface::filled(hint).rounded(if form == ItemForm::Cell { CELL_RADIUS } else { 0.0 })),
                under: if touched { mix(p.content, p.text, 0.06) } else { p.content },
                ink: p.text,
                quiet_ink: p.text_secondary,
                plate: None,
                focus_line: Some(p.accent),
            },
        }
    }

    fn stage(&self, p: &Palette) -> Option<Stage> {
        // The hue of the light is the accent's, softened by the theme's own ground.
        let accent = p.accent;
        let haze = mix(hex(0xA8BDD6), p.window, 0.25);
        let (sky, deep, lit) = p.brightness.dark_or(
            (
                Sky::Night,
                mix(mix(BLACK, accent, 0.10), p.window, 0.18),
                mix(mix(accent, hex(0xBFF2FF), 0.30), p.window, 0.12),
            ),
            (Sky::Day, mix(haze, accent, 0.34), mix(mix(WHITE, accent, 0.10), p.window, 0.12)),
        );
        Some(Stage { sky, deep, lit, gap: PANE_GAP })
    }

    fn pane_ground(&self, _: &Palette) -> Rgba {
        CLEAR
    }

    fn sizes(&self) -> Sizes {
        Sizes {
            tool_button: TOOL_BUTTON,
            head_inset: V2::ZERO,
            list_head: Some(Rounding::Top(PANE_RADIUS)),
            below_tab: 0.0,
        }
    }
}
