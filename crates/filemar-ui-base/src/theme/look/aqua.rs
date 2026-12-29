//! The Aqua look, after Mac OS X 10.5 Leopard: one light from above, metal in the window's bars, glass with a hard
//! step in the middle in the content, a line of light below every control, engraved text, and panes in front of
//! sheets of light. The grays are those measured in Leopard; they give the lightness, the theme gives hue and
//! strength. Dark themes have steps of their own, built the same way.

use super::made::Made;
use super::shade::{alpha, beside, hollow, inner, line_below, ring, shadow};
use super::tint::{Step, accent, gray, menu_button, slope};
use super::{
    Caption, CaptionMarks, CaptionPlace, DialogForm, DropMark, GroupForm, ItemForm, ItemSkin, ItemStanding, KnobShape,
    Look, MenuForm, OwnCorner, PageListForm, PairPlate, Part, PlaceMark, ProgressForm, Radii, Rounding, RowForm,
    ScrollForm, ScrollThumb, Seat, Sizes, SliderForm, SortMark, Stage, State, Surface, SwitchForm, TabForm, TickForm,
    TitleBarForm, TitlePlace, Titles, WindowButtons,
};
use crate::color::{Oklch, RgbaExt as _, SIGNAL_RED, hex, hex_alpha};
use crate::geom::{V2, v2};
use crate::theme::{Palette, metrics as m, mix};
use filemar_core::settings::SeeThrough;
use gpui::{Bands, BoxShadow, FontWeight, Hsla, Rgba, Sky, linear_color_stop, px};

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
/// Height of the glass buttons in the content.
const PUSH_BUTTON: f32 = 26.0;
/// The knob of a switch: it fills the track up to its outline.
const SWITCH_KNOB: f32 = 18.0;
/// Width of the outline of a control.
const RIM: f32 = 1.0;
/// What is left of the ink on a control that cannot be used.
const DIMMED: f32 = 0.5;
/// Where the hard step of glass lies.
const GLASS_STEP: f32 = 0.5;
/// The gray in the middle of the frame, in light and in dark themes.
const METAL_MIDDLE: (u32, u32) = (0xADADAD, 0x4A4D53);
/// The least contrast of text, and of quiet text, on that metal.
const TEXT_CONTRAST: f32 = 6.0;
const QUIET_CONTRAST: f32 = 4.5;
thread_local! {
    static MADE: Made<Aqua> = Made::new();
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Aqua {
    see_through: SeeThrough,
    /// An inactive window loses its color.
    window_active: bool,
}

impl Aqua {
    pub fn new(see_through: SeeThrough, window_active: bool) -> Aqua {
        Aqua { see_through, window_active }
    }

    /// `colors` drawn in this look.
    pub fn palette(self, colors: &'static Palette) -> &'static Palette {
        MADE.with(|made| {
            made.palette(self, colors, |colors| {
                let accent = Oklch::of(colors.accent);
                let accent = Oklch { chroma: accent.chroma * if self.window_active { 1.0 } else { 0.08 }, ..accent };
                // The bars' metal in the middle: what is written there must stay legible in every theme.
                let metal = gray(colors, colors.window, METAL_MIDDLE.0, METAL_MIDDLE.1);
                let text = colors.text.legible_on(metal, TEXT_CONTRAST);
                Palette {
                    text,
                    accent: accent.to_rgba(),
                    // Metal is darker than the flat bars: quiet text moves towards the text.
                    text_secondary: mix(colors.text_secondary, text, 0.45).legible_on(metal, QUIET_CONTRAST),
                    text_tertiary: mix(colors.text_tertiary, text, 0.35),
                    ..*colors
                }
            })
        })
    }

    /// Metal: grays evenly from top to bottom; an inactive window's is flatter and lighter.
    fn metal(&self, p: &Palette, day: &[u32], night: &[u32]) -> Bands {
        let last = (day.len() - 1).max(1) as f32;
        let stops = day.iter().zip(night).enumerate().map(|(i, (&day, &night))| {
            let color = gray(p, p.window, day, night);
            let color = if self.window_active { color } else { mix(color, p.window, 0.45) };
            linear_color_stop(color, i as f32 / last)
        });
        Bands::new(stops.collect()).unwrap_or_else(|| Bands::with_step([p.window.into(); 2], 1.0, [p.window.into(); 2]))
    }

    /// Clear glass, its four grays from the top.
    fn glass(p: &Palette, day: [u32; 4], night: [u32; 4]) -> Bands {
        let at = |i: usize| Hsla::from(gray(p, p.layer, day[i], night[i]));
        Bands::with_step([at(0), at(1)], GLASS_STEP, [at(2), at(3)])
    }

    /// Glass in the accent color, its four steps from the top.
    fn colored_glass(p: &Palette, day: [Step; 4], night: [Step; 4]) -> Bands {
        let steps = p.brightness.dark_or(night, day);
        let at = |i: usize| Hsla::from(accent(p, steps[i]));
        Bands::with_step([at(0), at(1)], GLASS_STEP, [at(2), at(3)])
    }

    /// Clear glass at rest.
    fn clear_glass(p: &Palette, state: State) -> Bands {
        match state {
            State::Hovered | State::ChosenHovered => {
                Self::glass(p, [0xFFFFFF, 0xFCFCFC, 0xF3F3F3, 0xFFFFFF], [0x747982, 0x656A72, 0x5A5E66, 0x6C717A])
            }
            State::Disabled => {
                Self::glass(p, [0xF3F3F3, 0xEEEEEE, 0xEAEAEA, 0xF0F0F0], [0x44474D, 0x3F4248, 0x3B3E44, 0x424549])
            }
            State::Rest | State::Pressed | State::Chosen | State::Focused => {
                Self::glass(p, [0xFFFFFF, 0xF6F6F6, 0xEAEAEA, 0xFBFBFB], [0x666B73, 0x575B63, 0x4C5057, 0x5C6169])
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
                [(0.62, 0.11, 0.0), (0.57, 0.12, 0.0), (0.525, 0.12, 0.0), (0.59, 0.11, 0.0)],
            ),
            State::Rest | State::Chosen | State::Focused | State::Disabled => Self::colored_glass(
                p,
                [(0.91, 0.045, 0.0), (0.83, 0.076, 0.0), (0.755, 0.112, 0.0), (0.975, 0.04, -40.0)],
                [(0.58, 0.11, 0.0), (0.53, 0.12, 0.0), (0.485, 0.12, 0.0), (0.55, 0.11, 0.0)],
            ),
        }
    }

    /// The outline of colored glass, all around and along its lower edge.
    fn lit_lines(p: &Palette) -> (Rgba, Rgba) {
        let (above, below) =
            p.brightness.dark_or(((0.24, 0.08, 0.0), (0.17, 0.06, 0.0)), ((0.47, 0.13, 6.0), (0.38, 0.12, 6.0)));
        (accent(p, above), accent(p, below))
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

    /// The gray that a glass control throws straight below itself: two sharp lines, nothing above or beside it.
    fn shade_below_glass(p: &Palette) -> [BoxShadow; 2] {
        let (near, far) = p.brightness.dark_or((0.30, 0.16), (0.16, 0.07));
        [BoxShadow::new(px(0.0), px(2.0), alpha(BLACK, far).into()), line_below(alpha(BLACK, near))]
    }

    /// The outline of a raised control and the light on its upper edge: `above` all around, `below` along the lower
    /// edge, which lies in the shade.
    fn rim(p: &Palette, above: Rgba, below: Rgba, shine: f32) -> [BoxShadow; 3] {
        [
            inner(RIM * 2.0, 0.0, 0.0, alpha(WHITE, p.brightness.dark_or(shine * 0.22, shine))),
            ring(above, RIM),
            inner(-RIM, 0.0, 0.0, below),
        ]
    }

    /// A control of glass in the content; `lit`: in the accent color.
    fn glass_control(p: &Palette, state: State, lit: bool, radius: f32) -> Surface {
        let colored = lit || state == State::Pressed;
        let glass = if colored { Self::lit_glass(p, state) } else { Self::clear_glass(p, state) };
        let (above, below) = match state {
            _ if colored => Self::lit_lines(p),
            State::Disabled => (gray(p, p.layer, 0xBDBDBD, 0x2A2C30), gray(p, p.layer, 0xB0B0B0, 0x25272B)),
            _ => (gray(p, p.layer, 0x8E8E8E, 0x17181B), gray(p, p.layer, 0x6C6C6C, 0x0C0D0F)),
        };
        let ink = match state {
            _ if colored => Self::lit_ink(p, state),
            State::Disabled => p.text_tertiary,
            _ => p.text,
        };
        let engraving = if state == State::Pressed {
            alpha(BLACK, 0.45)
        } else {
            p.brightness.dark_or(alpha(BLACK, 0.45), alpha(WHITE, if colored { 0.35 } else { 0.8 }))
        };
        let control = Surface::filled(glass).bordered(CLEAR).rounded(radius).inked(ink).engraved(engraving);
        let control = match state {
            State::Pressed => control.shaded([hollow(1.0, 3.0, 0.35), ring(above, RIM)]),
            State::Disabled => control.shaded(Self::rim(p, above, below, 0.4)),
            _ => control.shaded(Self::shade_below_glass(p)).shaded(Self::rim(
                p,
                above,
                below,
                if colored { 0.55 } else { 1.0 },
            )),
        };
        if state == State::Focused { control.shaded(focus_ring(p)) } else { control }
    }

    /// The metal of a raised control in the bars.
    fn raised_metal(&self, p: &Palette, state: State) -> Bands {
        match state {
            State::Hovered | State::ChosenHovered => {
                self.metal(p, &[0xFFFFFF, 0xF8F8F8, 0xEBEBEB, 0xDADADA], &[0x747981, 0x676B73, 0x595D64, 0x4F5359])
            }
            State::Rest | State::Pressed | State::Chosen | State::Focused | State::Disabled => {
                self.metal(p, &[0xFAFAFA, 0xECECEC, 0xD8D8D8, 0xC0C0C0], &[0x656A72, 0x585C64, 0x4B4F56, 0x41454B])
            }
        }
    }

    /// A plate of metal in the bars, its outline inside, so it takes no room.
    fn metal_plate(&self, p: &Palette, state: State, radius: f32) -> Surface {
        let above = gray(p, p.window, 0x5C5C5C, 0x18191C);
        let below = gray(p, p.window, 0x4A4A4A, 0x0D0E10);
        Surface::filled(self.raised_metal(p, state))
            .rounded(radius)
            .engraved(Self::engraving(p))
            .shaded([Self::light_below_metal(p)])
            .shaded(Self::rim(p, above, below, p.brightness.dark_or(0.6, 1.0)))
    }

    /// Metal pushed in: dark at the top, where its own edge shades it.
    fn sunk_metal(&self, p: &Palette, state: State) -> Surface {
        let pressed = state == State::Pressed;
        let fill = match state {
            State::Pressed => self.metal(p, &[0x868686, 0x929292, 0xA0A0A0], &[0x1E2023, 0x23252A, 0x2A2D32]),
            State::ChosenHovered => self.metal(p, &[0x3E3E3E, 0x505050, 0x606060], &[0x1E2023, 0x272A2E, 0x303338]),
            State::Rest | State::Hovered | State::Chosen | State::Focused | State::Disabled => {
                self.metal(p, &[0x303030, 0x404040, 0x505050], &[0x141518, 0x1C1E22, 0x25282C])
            }
        };
        let sunk = Surface::filled(fill).shaded([hollow(1.0, 3.0, p.brightness.dark_or(0.6, 0.35))]);
        if pressed {
            sunk.engraved(Self::engraving(p))
        } else {
            sunk.inked(accent(p, p.brightness.dark_or((0.83, 0.10, 0.0), (0.88, 0.085, 0.0))))
                .engraved(alpha(BLACK, 0.6))
        }
    }

    /// A control of metal that stands alone, without a row around it.
    fn metal_control(&self, p: &Palette, state: State, radius: f32) -> Surface {
        match state {
            State::Rest | State::Hovered | State::Focused => self.metal_plate(p, state, radius),
            State::Disabled => self.metal_plate(p, state, radius).inked(alpha(p.text, DIMMED)),
            State::Pressed | State::Chosen | State::ChosenHovered => {
                let line = gray(p, p.window, 0x4E4E4E, 0x0D0E10);
                self.sunk_metal(p, state).rounded(radius).shaded([ring(line, RIM), Self::light_below_metal(p)])
            }
        }
    }

    /// A button in a row of metal: the row is the metal, the button only its light and the seam to the one before it.
    fn tool_button(&self, p: &Palette, state: State, seat: Seat) -> Surface {
        let button = match state {
            State::Rest | State::Focused => Surface::filled(CLEAR).engraved(Self::engraving(p)),
            State::Hovered => {
                Surface::filled(alpha(WHITE, p.brightness.dark_or(0.10, 0.62))).engraved(Self::engraving(p))
            }
            State::Disabled => {
                // Its metal sinks back towards the bar.
                let bar = gray(p, p.window, 0xA8A8A8, 0x3A3C41);
                Surface::filled(alpha(bar, 0.42)).inked(alpha(p.text, DIMMED)).engraved(alpha(Self::engraving(p), 0.25))
            }
            State::Pressed | State::Chosen | State::ChosenHovered => self.sunk_metal(p, state),
        };
        let button = button.cornered(seat.corners(CONTROL_RADIUS - RIM));
        if !seat.follows() {
            return button;
        }
        let seam = gray(p, p.window, 0x828282, 0x26282D);
        let light = alpha(WHITE, p.brightness.dark_or(0.06, 0.45));
        button.shaded([beside(light, RIM * 2.0), beside(seam, RIM)])
    }

    /// A sunk field.
    fn sunk(p: &Palette, state: State, on_metal: bool) -> Surface {
        let line = if on_metal { p.window } else { p.layer };
        let field = Surface::filled(p.content)
            .bordered(gray(p, line, if on_metal { 0x5F5F5F } else { 0x8C8C8C }, 0x0B0C0E))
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
        accent(p, (step.0 + if touched { 0.04 } else { 0.0 }, step.1, step.2))
    }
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
                .bordered(p.divider)
                .engraved(p.brightness.dark_or(alpha(BLACK, 0.55), alpha(WHITE, 0.35)))
                .shaded([
                    inner(1.0, 0.0, 0.0, gray(p, p.window, 0xDCDCDC, 0x7B7F86)),
                    inner(-1.0, 0.0, 0.0, gray(p, p.window, 0x404040, 0x08090A)),
                ]),
            Part::WindowEdge => Surface::filled(CLEAR).bordered(p.divider),
            Part::CaptionMinimize | Part::CaptionMaximize => Surface::filled(match state {
                State::Hovered | State::ChosenHovered => mix(p.window, p.text, 0.10),
                State::Pressed => mix(p.window, p.text, 0.06),
                State::Rest | State::Chosen | State::Focused | State::Disabled => CLEAR,
            })
            .inked(p.text),
            Part::CaptionClose => match state {
                State::Hovered | State::ChosenHovered => Surface::filled(SIGNAL_RED).inked(WHITE),
                State::Pressed => Surface::filled(alpha(SIGNAL_RED, 0.85)).inked(WHITE),
                State::Rest | State::Chosen | State::Focused | State::Disabled => Surface::filled(CLEAR).inked(p.text),
            },
            Part::MenuTitle => Surface::filled(match state {
                State::Hovered | State::ChosenHovered | State::Pressed => mix(p.layer, p.text, 0.06),
                State::Chosen => mix(p.layer, p.text, 0.08),
                State::Rest | State::Focused | State::Disabled => CLEAR,
            }),
            Part::FieldButton => Surface::filled(match state {
                State::Hovered | State::ChosenHovered => mix(p.content, p.text, 0.09),
                State::Pressed => mix(p.content, p.text, 0.05),
                State::Rest | State::Chosen | State::Focused | State::Disabled => CLEAR,
            }),
            Part::DialogTitle | Part::AlertTitle => Surface::filled(CLEAR),
            Part::DialogClose | Part::DialogMaximize => Surface::filled(match state {
                State::Hovered | State::ChosenHovered => mix(p.popup, p.text, 0.08),
                State::Pressed => mix(p.popup, p.text, 0.14),
                State::Rest | State::Chosen | State::Focused | State::Disabled => CLEAR,
            })
            .inked(p.text_secondary),
            Part::Frame => Surface::filled(self.metal(p, &[0xC5C5C5, 0x969696], &[0x54575D, 0x2D2F33]))
                .engraved(Self::engraving(p))
                .shaded([shadow(3.0, 9.0, 0.0, 0.35), inner(-1.0, 0.0, 0.0, gray(p, p.window, 0x404040, 0x08090A))]),
            // The bars are one piece of metal, that of the frame.
            Part::Bar | Part::CommandBar => Surface::filled(CLEAR).bordered(CLEAR).engraved(Self::engraving(p)),
            // The status stands on the floor in front of the panes.
            Part::StatusBar => Surface::filled(CLEAR).bordered(CLEAR).inked(p.text).engraved(Self::engraving(p)),
            Part::Sidebar => {
                // Leopard's pale blue, for themes without a color of their own.
                let ground = gray(p, p.layer, 0xD6DDE5, 0x2B3139);
                Self::pane(p, ground, 1.0 - self.see_through.share() * 1.35)
            }
            Part::Files => Self::pane(p, p.content, 1.0 - self.see_through.share() * 0.55),
            Part::SideColumn => {
                Self::pane(p, gray(p, p.layer, 0xE8E8E8, 0x34373D), 1.0 - self.see_through.share() * 0.8)
            }
            Part::WindowBody | Part::ScrollTrack | Part::ScrollArrow | Part::ScrollBox => Surface::filled(CLEAR),
            Part::Separator => Surface::filled(p.divider),
            Part::Reflection => {
                let mirrored = |strength: f32| Hsla::from(alpha(p.content, strength * night(0.5, 0.45)));
                Surface::filled(Bands::with_step([mirrored(1.0), mirrored(0.35)], 0.5, [mirrored(0.35), mirrored(0.0)]))
                    .rounded_above(PANE_RADIUS)
            }
            Part::Shelf => Surface::filled(CLEAR),
            Part::Tab if chosen => Surface::filled(self.metal(p, &[0xDEDEDE, 0xC5C5C5], &[0x6B6F76, 0x54575D]))
                .bordered(gray(p, p.window, 0x404040, 0x08090A))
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
            // The rows are plates of their own: the space between them says enough.
            Part::ToolDivider => Surface::filled(CLEAR),
            Part::TabPair => {
                Surface::filled(mix(p.window, p.text, p.brightness.dark_or(0.045, 0.08))).bordered(p.divider)
            }
            Part::HalfHead => Surface::filled(if chosen { p.layer } else { p.window }).bordered(p.divider),
            Part::ToolRow => self.metal_plate(p, State::Rest, CONTROL_RADIUS),
            Part::ToolButton(seat) => self.tool_button(p, state, seat),
            Part::BarField => Self::sunk(p, state, true),
            Part::Strip => Surface::filled(self.metal(p, &[0xC5C5C5, 0x969696], &[0x54575D, 0x2D2F33]))
                .bordered(gray(p, p.window, 0x404040, 0x08090A))
                .engraved(Self::engraving(p))
                .shaded([inner(1.0, 0.0, 0.0, alpha(WHITE, night(0.2, 0.6)))]),
            Part::Pill if chosen => self.metal_control(p, State::Rest, CONTROL_RADIUS),
            Part::Pill => self.surface(Part::Tab, state, p),
            Part::MenuEntry => {
                let ground = self.selected_row(p, false);
                Surface::filled(ground).inked(ground.text_on())
            }
            Part::MenuButton => Surface::filled(menu_button(state, p)),
            Part::Chip => self.metal_control(p, state, ROUND),
            Part::Button => Self::glass_control(p, state, false, ROUND),
            Part::PrimaryButton | Part::ActionButton => Self::glass_control(p, state, true, ROUND),
            Part::DropDown => Self::glass_control(p, state, false, CONTROL_RADIUS),
            // The colored end with the arrows, inside the box's outline.
            Part::DropDownEnd => Surface::filled(Self::lit_glass(p, State::Rest))
                .cornered(Rounding::Right(CONTROL_RADIUS - RIM))
                .inked(Self::lit_ink(p, State::Rest))
                .shaded([beside(Self::lit_lines(p).0, RIM)]),
            Part::IconButton => Self::glass_control(p, state, chosen, CONTROL_RADIUS),
            Part::CheckMark | Part::RadioRing => Self::glass_control(p, state, chosen, CONTROL_RADIUS),
            // A groove the knob runs in, filled with the accent color while it is on.
            Part::Switch => {
                let track = if chosen {
                    let steps = p.brightness.dark_or([(0.42, 0.12), (0.56, 0.14)], [(0.56, 0.15), (0.70, 0.13)]);
                    let [top, bottom] = steps.map(|(lightness, strength)| accent(p, (lightness, strength, 0.0)));
                    slope(top, bottom)
                } else {
                    slope(gray(p, p.layer, 0xB4B4B4, 0x15171A), gray(p, p.layer, 0xD6D6D6, 0x2A2D31))
                };
                let line = if chosen { Self::lit_lines(p).0 } else { gray(p, p.layer, 0x8E8E8E, 0x0C0D0F) };
                Surface::filled(track).bordered(CLEAR).rounded(ROUND).shaded([
                    hollow(1.0, 3.0, night(0.6, 0.30)),
                    ring(line, RIM),
                    line_below(alpha(WHITE, night(0.10, 0.75))),
                ])
            }
            // A ball lit from above, light in dark themes too: it has to stand out from its groove.
            Part::SwitchKnob => {
                let ball = if state == State::Disabled {
                    Self::glass(p, [0xF3F3F3, 0xEEEEEE, 0xEAEAEA, 0xF0F0F0], [0x6B6F76, 0x63676E, 0x5C6067, 0x64686F])
                } else {
                    Self::glass(p, [0xFFFFFF, 0xF4F4F4, 0xE9E9E9, 0xFBFBFB], [0xE6E9ED, 0xCDD1D7, 0xBFC3CA, 0xD6DADF])
                };
                let line = gray(p, p.layer, 0x7C7C7C, 0x0C0D0F);
                Surface::filled(ball).rounded(ROUND).shaded([
                    shadow(1.0, 2.0, 0.0, night(0.5, 0.3)),
                    inner(RIM * 2.0, 0.0, 0.0, alpha(WHITE, 0.8)),
                    ring(line, RIM),
                ])
            }
            Part::Knob => {
                let knob = Self::glass_control(p, State::Chosen, true, ROUND).marked(CLEAR);
                // Nothing is written on it: brighter than a button, so it stands out from its groove.
                let ball = Self::colored_glass(
                    p,
                    [(0.91, 0.045, 0.0), (0.83, 0.076, 0.0), (0.755, 0.112, 0.0), (0.975, 0.04, -40.0)],
                    [(0.82, 0.07, 0.0), (0.72, 0.11, 0.0), (0.64, 0.13, 0.0), (0.78, 0.10, 0.0)],
                );
                Surface { fill: ball.into(), ..knob }
            }
            Part::Groove => {
                let at = |day, night| gray(p, p.layer, day, night).into();
                Surface::filled(Bands::with_step(
                    [at(0x5D5D5D, 0x050607), at(0x8E8E8E, 0x17191B)],
                    0.35,
                    [at(0x8E8E8E, 0x17191B), at(0xA8A8A8, 0x2B2E32)],
                ))
                .shaded([line_below(alpha(WHITE, night(0.10, 0.75)))])
            }
            Part::GrooveFilled => Surface::filled(alpha(accent(p, (0.62, 0.14, 0.0)), 0.75)),
            Part::ProgressTrack => Self::glass_control(p, State::Rest, false, 0.0)
                .shaded([ring(gray(p, p.layer, 0x9A9A9A, 0x0C0D0F), 1.0)]),
            Part::ProgressDone => {
                Self::glass_control(p, State::Chosen, true, 0.0).shaded([ring(Self::lit_lines(p).0, RIM)])
            }
            Part::Field => Self::sunk(p, state, false),
            Part::Group => Surface::filled(alpha(gray(p, p.layer, 0xE1E1E1, 0x2B2E33), 0.7))
                .bordered(alpha(BLACK, night(0.5, 0.18)))
                .rounded(CONTROL_RADIUS)
                .shaded([hollow(1.0, 2.0, night(0.4, 0.14)), line_below(alpha(WHITE, night(0.08, 0.7)))]),
            Part::SideEntry if chosen => {
                let steps = p.brightness.dark_or(((0.58, 0.12), (0.42, 0.13)), ((0.66, 0.11), (0.46, 0.14)));
                let at = |(lightness, strength)| Hsla::from(accent(p, (lightness, strength, 0.0)));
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
            Part::PageList => Surface::filled(CLEAR),
            Part::PageEntry => self.surface(Part::SideEntry, state, p).marked(CLEAR),
            Part::Popup | Part::Tooltip => Surface::filled(alpha(p.popup, 0.97))
                .bordered(alpha(BLACK, night(0.7, 0.28)))
                .rounded(WINDOW_RADIUS)
                .engraved(CLEAR)
                .shaded([
                    shadow(8.0, 20.0, 0.0, night(0.6, 0.34)),
                    inner(1.0, 0.0, 0.0, alpha(WHITE, night(0.12, 0.9))),
                ]),
            Part::Dialog | Part::Alert => Surface::filled(gray(p, p.popup, 0xE8E8E8, 0x34373D))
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
                    .bordered(gray(p, p.layer, 0xB3B3B3, 0x0A0B0C))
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
                Surface::filled(head).bordered(gray(p, p.layer, 0xB3B3B3, 0x0A0B0C)).inked(p.text)
            }
        }
    }

    fn item(&self, form: ItemForm, standing: ItemStanding, p: &Palette) -> ItemSkin {
        let touched = standing.touched || standing.pressed;
        let row = if standing.idle {
            gray(p, p.layer, if touched { 0x9A9A9A } else { 0x8B929C }, if touched { 0x656A73 } else { 0x585D66 })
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
        Some(Stage { sky, deep, lit })
    }

    fn pane_ground(&self, _: &Palette) -> Rgba {
        CLEAR
    }

    fn focus_line(&self, p: &Palette) -> Rgba {
        p.accent
    }

    fn drop_mark(&self) -> DropMark {
        DropMark::UpAndDown
    }

    fn sort_mark(&self) -> SortMark {
        SortMark::AtEdge
    }

    fn sizes(&self) -> Sizes {
        Sizes {
            radii: Radii { control: 4.0, overlay: 8.0, tab: 8.0, panel: 6.0, pill: ROUND },
            title_bar: TitleBarForm::Joined,
            window_frame: 0.0,
            buttons: WindowButtons::Own {
                caption: Caption {
                    button: v2(m::CAPTION_BUTTON_WIDTH, m::TITLE_BAR_HEIGHT),
                    close: v2(m::CAPTION_BUTTON_WIDTH, m::TITLE_BAR_HEIGHT),
                    place: CaptionPlace::AtEnd,
                    marks: CaptionMarks::Symbols,
                    mark: 12.0,
                    gap: 0.0,
                    drop: m::TAB_TOP_GAP / 2.0,
                    end: 0.0,
                },
                corner: OwnCorner { close: v2(20.0, 20.0), place: CaptionPlace::AtEnd, inset: v2(4.0, 4.0) },
            },
            dialog: DialogForm {
                title_bar: 0.0,
                frame: 0.0,
                title: TitlePlace::Middle,
                behind: super::Behind::Dimmed,
                alert: None,
                buttons: super::ButtonRow::USUAL,
            },
            slider: SliderForm { knob: v2(20.0, 20.0), groove: 4.0, shape: KnobShape::Plate },
            scroll: ScrollForm::Overlay(ScrollThumb { width: 4.0, active_width: 7.0, radius: ROUND }),
            progress: ProgressForm::THIN,
            tab: TabForm::Plate,
            titles: Titles {
                weight: FontWeight::SEMIBOLD,
                growth: 0.0,
                front_tab: FontWeight::SEMIBOLD,
                default_button: FontWeight::MEDIUM,
                line: Titles::LINE,
                below: 6.0,
            },
            pair_plate: PairPlate { head: 2.0, end: 0.0, foot: 2.0 },
            check: 18.0,
            tick: TickForm::USUAL,
            radio_dot: 8.0,
            place_mark: PlaceMark { width: 3.0, side_height: 14.0, page_height: 16.0, radius: 2.0 },
            rows: RowForm::INSET,
            menu: MenuForm::INSET,
            group: GroupForm::CARD,
            page_list: PageListForm::Divided,
            switch: SwitchForm::Track {
                track: v2(m::SWITCH_WIDTH, m::SWITCH_HEIGHT),
                knob: v2(SWITCH_KNOB, SWITCH_KNOB),
                worded: true,
            },
            arrows: super::ArrowForm::Lines,
            in_effect: super::EffectMark::Accent,
            item_line: 0.0,
            focused_foot: 2.0,
            tool_button: TOOL_BUTTON,
            tool_rim: RIM,
            tool_gap: 0.0,
            nav_gap: 8.0,
            bar_field: TOOL_BUTTON,
            push_button: PUSH_BUTTON,
            strip_button: m::NEW_TAB_BUTTON,
            small_button: 24.0,
            field: m::CONTROL_HEIGHT,
            field_line: None,
            head_boxes: false,
            head_inset: V2::ZERO,
            head_line_inset: 7.0,
            list_head: Some(Rounding::Top(PANE_RADIUS)),
            below_tab: 0.0,
            pane_gap: PANE_GAP,
        }
    }

    fn shows_activity(&self) -> bool {
        true
    }
}
