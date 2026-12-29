//! The look of macOS 26 "Tahoe": the whole window is one ground, on which the navigation pane and the preview float
//! as panels of glass with wide round corners, the tools are gathered in capsules of glass, the window's buttons are
//! three colored lights at its left end, push buttons are capsules, and the accent color fills what is selected.
//! Glass is drawn by what light does at its edges: a bright line inside the upper edge, a fainter one inside the
//! lower, a hairline around it and a soft shadow below. Everything else is a trace of the text color, so that every
//! theme gives the look its own colors.

use super::made::Made;
use super::shade::{alpha, around, hollow, inner, ring, shadow};
use super::tint::{menu_button, slope};
use super::{
    AlertForm, Behind, ButtonOrder, ButtonRow, Caption, CaptionMarks, CaptionPlace, DialogForm, DropMark, GroupForm,
    ItemForm, ItemSkin, ItemStanding, KnobShape, Look, MenuForm, OwnCorner, PageListForm, PairPlate, Part, PlaceMark,
    ProgressForm, Radii, RowForm, ScrollForm, ScrollThumb, Sizes, SliderForm, SortMark, Stage, State, Surface,
    SwitchForm, TabForm, TickForm, TitleBarForm, TitlePlace, Titles, WindowButtons,
};
use crate::color::{Oklch, RgbaExt as _, hex, hex_alpha};
use crate::geom::v2;
use crate::theme::{Palette, metrics as m, mix};
use gpui::{BoxShadow, FontWeight, Rgba};

/// No fill.
const CLEAR: Rgba = hex_alpha(0, 0.0);
const WHITE: Rgba = hex(0xFFFFFF);
const BLACK: Rgba = hex(0x000000);
/// Corners that make anything a capsule.
const ROUND: f32 = 100.0;
/// Corners of the floating panels.
const PANEL_RADIUS: f32 = 16.0;
/// Corners of text fields and of highlighted entries.
const CONTROL_RADIUS: f32 = 8.0;
/// Corners of a check box.
const CHECK_RADIUS: f32 = 5.0;
/// Corners of menus and cards.
const POPUP_RADIUS: f32 = 13.0;
/// Corners of a tooltip.
const TOOLTIP_RADIUS: f32 = 7.0;
/// How far the card of the settings' page list keeps off the dialog's edges.
const CARD_INSET: f32 = 8.0;
/// What the ground of a light theme takes of the text color, so that glass is lighter than what it floats over.
const GROUND_TINT: f32 = 0.03;
/// What a line between rows or panes takes of the text color.
const DIVIDER: f32 = 0.11;
/// Corners of dialogs.
const DIALOG_RADIUS: f32 = 22.0;
/// Corners of a selected icon cell and of a box around related rows.
const CELL_RADIUS: f32 = 12.0;
/// Space around and between the panels.
const PANE_GAP: f32 = 8.0;
/// Diameter of the window's lights.
const LIGHT: f32 = 14.0;
/// The window's lights: close, minimize, maximize.
const LIGHT_RED: Rgba = hex(0xFF5F57);
const LIGHT_YELLOW: Rgba = hex(0xFEBC2E);
const LIGHT_GREEN: Rgba = hex(0x28C840);
/// Height of a capsule of tools, and of the rim of glass around its buttons.
const TOOL_ROW: f32 = 32.0;
const TOOL_RIM: f32 = 3.0;
/// Height of push buttons and text fields.
const CONTROL: f32 = 28.0;
/// The knob of a switch and of a slider: wider than high.
const SWITCH_TRACK: (f32, f32) = (40.0, 22.0);
const SWITCH_KNOB: (f32, f32) = (26.0, 18.0);
const SLIDER_KNOB: (f32, f32) = (24.0, 16.0);
/// Width of the ring around what has the keyboard.
const FOCUS_RING: f32 = 3.0;
/// What an inactive window keeps of the accent's strength of color.
const INACTIVE_CHROMA: f32 = 0.08;
/// How light the accent color is as a fill, at most and at least: white stays legible on it, and it stands out from
/// dark grounds.
const FILL_LIGHTNESS: (f32, f32) = (0.50, 0.60);
/// What a fill in an inactive window takes of the text color instead of the accent.
const INACTIVE_FILL: f32 = 0.20;

/// How much of the text color lies over the ground.
mod share {
    /// More under the pointer, and more again when pressed: in dark themes, in light ones.
    pub(super) const HOVER: (f32, f32) = (0.075, 0.045);
    pub(super) const PRESS: (f32, f32) = (0.14, 0.10);
    /// A push button, the track of a progress bar.
    pub(super) const BUTTON: (f32, f32) = (0.12, 0.075);
    /// The shown place in the navigation pane, the plate around a selected icon.
    pub(super) const ON: (f32, f32) = (0.13, 0.10);
    /// The track of a switch that is off, the groove of a slider.
    pub(super) const TRACK: (f32, f32) = (0.24, 0.16);
    /// The outline of a box that takes input.
    pub(super) const FRAME: (f32, f32) = (0.26, 0.20);
    /// A hairline.
    pub(super) const LINE: f32 = 0.10;
    /// Ink of what cannot be used.
    pub(super) const DISABLED: f32 = 0.38;
}

/// The share for the brightness of `p`.
fn share_of(p: &Palette, (dark, light): (f32, f32)) -> f32 {
    p.brightness.dark_or(dark, light)
}

thread_local! {
    static MADE: Made<Tahoe> = Made::new();
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tahoe {
    /// An inactive window loses its color.
    window_active: bool,
}

impl Tahoe {
    pub fn new(window_active: bool) -> Tahoe {
        Tahoe { window_active }
    }

    /// `colors` drawn in this look: title bar, bars and files share the ground of the files.
    pub fn palette(self, colors: &'static Palette) -> &'static Palette {
        MADE.with(|made| {
            made.palette(self, colors, |colors| {
                let accent = Oklch::of(colors.accent);
                let strength = if self.window_active { 1.0 } else { INACTIVE_CHROMA };
                let ground = colors.brightness.dark_or(colors.content, mix(colors.content, colors.text, GROUND_TINT));
                Palette {
                    window: ground,
                    layer: ground,
                    content: ground,
                    divider: mix(ground, colors.text, DIVIDER),
                    accent: Oklch { chroma: accent.chroma * strength, ..accent }.to_rgba(),
                    ..*colors
                }
            })
        })
    }

    /// A trace of the text color: `rest` of it, more under the pointer and when pressed.
    fn trace(p: &Palette, state: State, rest: f32) -> Rgba {
        let share = match state {
            State::Hovered | State::ChosenHovered => rest + share_of(p, share::HOVER),
            State::Pressed => rest + share_of(p, share::PRESS),
            State::Rest | State::Chosen | State::Focused | State::Disabled => rest,
        };
        alpha(p.text, share)
    }

    /// The body of glass: lighter than the ground it floats over.
    fn glass_body(p: &Palette, state: State) -> Rgba {
        let body = p.brightness.dark_or(mix(p.content, WHITE, 0.09), mix(p.content, WHITE, 0.9));
        match state {
            State::Hovered | State::ChosenHovered => mix(body, p.text, share_of(p, share::HOVER)),
            State::Pressed => mix(body, p.text, share_of(p, share::PRESS)),
            State::Rest | State::Chosen | State::Focused | State::Disabled => body,
        }
    }

    /// What light does at the edges of glass: a bright line inside the upper edge and a hairline around, which is
    /// all but gone in dark themes, where the light alone draws the edge.
    fn glass_edges(p: &Palette) -> [BoxShadow; 2] {
        [
            ring(p.brightness.dark_or(alpha(WHITE, 0.05), alpha(BLACK, 0.09)), 1.0),
            inner(1.0, 0.0, 0.0, alpha(WHITE, p.brightness.dark_or(0.17, 1.0))),
        ]
    }

    /// The shadow of something that floats a little above the ground. It is faint beyond 3 pixels: bars and tabs cut
    /// off what reaches farther.
    fn floating(p: &Palette) -> [BoxShadow; 2] {
        [
            shadow(1.0, 2.0, 0.0, p.brightness.dark_or(0.35, 0.09)),
            shadow(2.0, 5.0, 0.0, p.brightness.dark_or(0.20, 0.05)),
        ]
    }

    /// A piece of glass that floats over the ground, with corners of `radius`.
    fn glass(p: &Palette, state: State, radius: f32) -> Surface {
        Surface::filled(Self::glass_body(p, state))
            .bordered(CLEAR)
            .rounded(radius)
            .inked(p.text)
            .shaded(Self::floating(p))
            .shaded(Self::glass_edges(p))
    }

    /// A panel of glass beside the files.
    fn panel(p: &Palette) -> Surface {
        let body = p.brightness.dark_or(mix(p.content, WHITE, 0.05), mix(p.content, WHITE, 0.45));
        Surface::filled(body)
            .bordered(CLEAR)
            .rounded(PANEL_RADIUS)
            .shaded([
                shadow(1.0, 3.0, 0.0, p.brightness.dark_or(0.30, 0.05)),
                shadow(8.0, 24.0, 0.0, p.brightness.dark_or(0.36, 0.10)),
            ])
            .shaded(Self::glass_edges(p))
    }

    /// The accent color as a fill: neither as light as dark themes have it nor as dark as some light ones do. An
    /// inactive window has gray instead.
    fn fill(&self, p: &Palette) -> Rgba {
        if !self.window_active {
            return mix(p.content, p.text, INACTIVE_FILL);
        }
        let accent = Oklch::of(p.accent);
        Oklch { lightness: accent.lightness.clamp(FILL_LIGHTNESS.0, FILL_LIGHTNESS.1), ..accent }.to_rgba()
    }

    /// [`Self::fill`] as a control in `state` has it.
    fn accent_body(&self, p: &Palette, state: State) -> Rgba {
        let fill = self.fill(p);
        match state {
            State::Hovered | State::ChosenHovered => mix(fill, WHITE, 0.10),
            State::Pressed => mix(fill, BLACK, 0.14),
            State::Rest | State::Chosen | State::Focused | State::Disabled => fill,
        }
    }

    /// Something filled with the accent color: the default button, a checked box.
    fn lit(&self, p: &Palette, state: State, radius: f32) -> Surface {
        let body = self.accent_body(p, state);
        let ink = body.text_on();
        Surface::filled(slope(mix(body, WHITE, 0.05), body))
            .bordered(CLEAR)
            .rounded(radius)
            .inked(ink)
            .marked(ink)
            .shaded([shadow(1.0, 2.0, 0.0, 0.12)])
    }

    /// Something that cannot be used: a breath of the text color, with pale ink.
    fn unusable(p: &Palette, radius: f32) -> Surface {
        let ink = alpha(p.text, share::DISABLED);
        Surface::filled(alpha(p.text, share_of(p, share::BUTTON) / 2.0))
            .bordered(CLEAR)
            .rounded(radius)
            .inked(ink)
            .marked(ink)
    }

    /// The ring around what has the keyboard.
    fn focus_ring(p: &Palette) -> BoxShadow {
        around(alpha(p.accent, 0.5), FOCUS_RING)
    }

    /// `surface`, with the ring while it has the keyboard in the active window.
    fn focusable(&self, surface: Surface, state: State, p: &Palette) -> Surface {
        if state == State::Focused && self.window_active { surface.shaded([Self::focus_ring(p)]) } else { surface }
    }

    /// A push button: a capsule in a trace of the text color.
    fn button(&self, p: &Palette, state: State) -> Surface {
        if state == State::Disabled {
            return Self::unusable(p, ROUND);
        }
        let button = Surface::filled(Self::trace(p, state, share_of(p, share::BUTTON)))
            .bordered(CLEAR)
            .rounded(ROUND)
            .inked(p.text)
            .shaded([inner(1.0, 0.0, 0.0, alpha(WHITE, p.brightness.dark_or(0.07, 0.55)))]);
        self.focusable(button, state, p)
    }

    /// A box that takes input: lighter than the ground, in a hairline; with the keyboard, in the ring alone.
    fn field(&self, p: &Palette, state: State, radius: f32) -> Surface {
        let body = p.brightness.dark_or(alpha(WHITE, 0.10), mix(p.content, WHITE, 0.9));
        let field = Surface::filled(body).bordered(CLEAR).rounded(radius).inked(p.text);
        let frame = ring(alpha(p.text, share_of(p, share::FRAME)), 1.0);
        match state {
            State::Focused if self.window_active => {
                field.shaded([ring(alpha(p.accent, 0.7), 1.0), Self::focus_ring(p)])
            }
            State::Rest
            | State::Hovered
            | State::Pressed
            | State::Chosen
            | State::ChosenHovered
            | State::Focused
            | State::Disabled => field.shaded([hollow(1.0, 2.0, p.brightness.dark_or(0.20, 0.04)), frame]),
        }
    }

    /// The box of a check box or the ring of a radio button, with corners of `radius`.
    fn check(&self, p: &Palette, state: State, radius: f32) -> Surface {
        match state {
            State::Chosen | State::ChosenHovered => self.lit(p, state, radius),
            State::Rest | State::Hovered | State::Pressed | State::Focused | State::Disabled => {
                self.field(p, state, radius)
            }
        }
    }

    /// One of the window's lights; it shows its mark under the pointer.
    fn light(&self, color: Rgba, state: State, p: &Palette) -> Surface {
        let (body, mark) = match state {
            State::Hovered | State::ChosenHovered => (color, alpha(BLACK, 0.55)),
            State::Pressed => (mix(color, BLACK, 0.2), alpha(BLACK, 0.6)),
            State::Rest | State::Chosen | State::Focused | State::Disabled if self.window_active => (color, CLEAR),
            State::Rest | State::Chosen | State::Focused | State::Disabled => {
                (alpha(p.text, p.brightness.dark_or(0.20, 0.15)), CLEAR)
            }
        };
        Surface::filled(body).rounded(ROUND).marked(mark).shaded([ring(alpha(BLACK, 0.12), 1.0)])
    }

    /// The knob of a switch or of a slider: a white capsule that floats.
    fn knob(p: &Palette, state: State) -> Surface {
        let body = if state == State::Disabled { mix(p.content, WHITE, 0.7) } else { WHITE };
        Surface::filled(body).bordered(CLEAR).rounded(ROUND).marked(CLEAR).shaded([
            shadow(1.0, 3.0, 0.0, p.brightness.dark_or(0.45, 0.20)),
            shadow(0.0, 0.0, 1.0, p.brightness.dark_or(0.20, 0.06)),
        ])
    }

    /// What a selected row is filled with.
    fn selected_row(&self, p: &Palette, standing: ItemStanding) -> Rgba {
        let touched = standing.touched || standing.pressed;
        let row = match (standing.idle || !self.window_active, touched) {
            (true, false) => mix(p.content, p.text, 0.13),
            (true, true) => mix(p.content, p.text, 0.17),
            (false, false) => self.fill(p),
            (false, true) => mix(self.fill(p), WHITE, 0.08),
        };
        if standing.pressed { mix(row, BLACK, 0.07) } else { row }
    }
}

impl Look for Tahoe {
    fn surface(&self, part: Part, state: State, p: &Palette) -> Surface {
        let chosen = matches!(state, State::Chosen | State::ChosenHovered);
        let line = alpha(p.text, share::LINE);
        match part {
            Part::TabStrip => Surface::filled(p.window).bordered(line),
            Part::WindowEdge => Surface::filled(CLEAR).bordered(p.divider),
            Part::CaptionClose => self.light(LIGHT_RED, state, p),
            Part::CaptionMinimize => self.light(LIGHT_YELLOW, state, p),
            Part::CaptionMaximize => self.light(LIGHT_GREEN, state, p),
            Part::MenuTitle => Surface::filled(match state {
                State::Chosen | State::ChosenHovered => alpha(p.text, share_of(p, share::ON)),
                State::Rest | State::Hovered | State::Pressed | State::Focused | State::Disabled => {
                    Self::trace(p, state, 0.0)
                }
            })
            .rounded(CONTROL_RADIUS),
            Part::FieldButton | Part::StripButton => Surface::filled(Self::trace(p, state, 0.0)).rounded(ROUND),
            Part::DialogTitle | Part::AlertTitle => Surface::filled(CLEAR),
            Part::DialogClose | Part::DialogMaximize => {
                Surface::filled(Self::trace(p, state, share_of(p, share::BUTTON)))
                    .rounded(ROUND)
                    .inked(p.text_secondary)
            }
            // Bars and files are the window's one ground.
            Part::Frame | Part::Bar | Part::CommandBar | Part::Files | Part::Shelf => {
                Surface::filled(CLEAR).bordered(CLEAR)
            }
            Part::StatusBar => Surface::filled(CLEAR).bordered(CLEAR).inked(p.text_secondary),
            Part::Sidebar | Part::SideColumn => Self::panel(p),
            // A card like the navigation pane's, without its shadow: it lies in the dialog.
            Part::PageList => Surface::filled(alpha(p.text, p.brightness.dark_or(0.05, 0.04)))
                .rounded(DIALOG_RADIUS - CARD_INSET)
                .shaded([ring(alpha(p.text, 0.06), 1.0)]),
            Part::WindowBody
            | Part::Reflection
            | Part::ToolDivider
            | Part::ScrollTrack
            | Part::ScrollArrow
            | Part::ScrollBox => Surface::filled(CLEAR),
            Part::Separator => Surface::filled(line),
            Part::Tab | Part::Pill if chosen => Self::glass(p, State::Rest, ROUND),
            Part::Tab | Part::Pill => Surface::filled(Self::trace(p, state, 0.0)).rounded(ROUND),
            Part::TabPair => Surface::filled(alpha(p.text, share_of(p, share::HOVER))).bordered(CLEAR),
            Part::HalfHead => {
                Surface::filled(if chosen { alpha(p.text, share_of(p, share::HOVER)) } else { CLEAR }).bordered(line)
            }
            Part::ToolRow => Self::glass(p, State::Rest, ROUND),
            // Each is a capsule of its own inside the row's glass.
            Part::ToolButton(_) => match state {
                // In the accent color, so that it is not taken for one under the pointer.
                State::Chosen => {
                    Surface::filled(alpha(p.accent, p.brightness.dark_or(0.24, 0.15))).rounded(ROUND).marked(p.accent)
                }
                State::ChosenHovered => {
                    Surface::filled(alpha(p.accent, p.brightness.dark_or(0.32, 0.22))).rounded(ROUND).marked(p.accent)
                }
                State::Disabled => Surface::filled(CLEAR).rounded(ROUND).inked(alpha(p.text, share::DISABLED)),
                State::Rest | State::Hovered | State::Pressed | State::Focused => {
                    Surface::filled(Self::trace(p, state, 0.0)).rounded(ROUND)
                }
            },
            Part::BarField => self.focusable(Self::glass(p, State::Rest, ROUND), state, p),
            Part::Strip => Surface::filled(CLEAR).bordered(line),
            Part::MenuEntry => {
                let fill = self.fill(p);
                Surface::filled(fill).rounded(CONTROL_RADIUS).inked(fill.text_on()).marked(fill.text_on())
            }
            Part::MenuButton => Surface::filled(menu_button(state, p)),
            // Glass like the tools beside them; one that filters is tinted with the accent color.
            Part::Chip if chosen => {
                let tint = if state == State::Chosen { 0.20 } else { 0.28 };
                let chip = Self::glass(p, State::Rest, ROUND);
                Surface { fill: mix(Self::glass_body(p, State::Rest), p.accent, tint).into(), ..chip }
            }
            Part::Chip => Self::glass(p, state, ROUND),
            Part::Button | Part::DropDown => self.button(p, state),
            Part::DropDownEnd => Surface::filled(CLEAR).inked(p.text_secondary),
            Part::PrimaryButton | Part::ActionButton => match state {
                State::Disabled => Self::unusable(p, ROUND),
                State::Rest
                | State::Hovered
                | State::Pressed
                | State::Chosen
                | State::ChosenHovered
                | State::Focused => self.focusable(self.lit(p, state, ROUND), state, p),
            },
            Part::IconButton if chosen => self.lit(p, state, ROUND),
            Part::IconButton => self.button(p, state).marked(p.text_secondary),
            Part::CheckMark => self.check(p, state, CHECK_RADIUS),
            Part::RadioRing => self.check(p, state, ROUND),
            Part::Switch => {
                let track = match state {
                    State::Chosen | State::ChosenHovered => self.accent_body(p, state),
                    State::Disabled => alpha(p.text, share_of(p, share::TRACK) / 2.0),
                    State::Rest | State::Hovered | State::Pressed | State::Focused => {
                        Self::trace(p, state, share_of(p, share::TRACK))
                    }
                };
                Surface::filled(track).bordered(CLEAR).rounded(ROUND)
            }
            Part::SwitchKnob | Part::Knob => Self::knob(p, state),
            Part::Groove => Surface::filled(alpha(p.text, share_of(p, share::TRACK))),
            Part::ProgressTrack => Surface::filled(alpha(p.text, share_of(p, share::BUTTON))),
            Part::GrooveFilled | Part::ProgressDone => Surface::filled(self.fill(p)),
            Part::Field => self.field(p, state, CONTROL_RADIUS),
            Part::Group => Surface::filled(alpha(p.text, 0.035)).bordered(alpha(p.text, 0.06)).rounded(CELL_RADIUS),
            Part::SideEntry => Surface::filled(match state {
                State::Chosen => alpha(p.text, share_of(p, share::ON)),
                State::ChosenHovered => alpha(p.text, share_of(p, share::ON) + share_of(p, share::HOVER)),
                State::Rest | State::Hovered | State::Pressed | State::Focused | State::Disabled => {
                    Self::trace(p, state, 0.0)
                }
            })
            .rounded(CONTROL_RADIUS),
            Part::PageEntry if chosen => {
                let fill = self.fill(p);
                Surface::filled(fill).rounded(CONTROL_RADIUS).inked(fill.text_on()).marked(CLEAR)
            }
            Part::PageEntry => Surface::filled(Self::trace(p, state, 0.0)).rounded(CONTROL_RADIUS).inked(p.text),
            Part::Popup => Surface::filled(p.brightness.dark_or(p.popup, mix(p.popup, WHITE, 0.5)))
                .bordered(alpha(p.text, p.brightness.dark_or(0.16, 0.10)))
                .rounded(POPUP_RADIUS)
                .shaded([
                    shadow(10.0, 30.0, 0.0, p.brightness.dark_or(0.50, 0.22)),
                    shadow(2.0, 6.0, 0.0, 0.08),
                    inner(1.0, 0.0, 0.0, alpha(WHITE, p.brightness.dark_or(0.10, 0.9))),
                ]),
            Part::Tooltip => Surface::filled(p.brightness.dark_or(mix(p.popup, WHITE, 0.07), mix(p.popup, WHITE, 0.4)))
                .bordered(alpha(p.text, 0.12))
                .rounded(TOOLTIP_RADIUS)
                .shaded([shadow(2.0, 8.0, 0.0, p.brightness.dark_or(0.40, 0.18))]),
            Part::Dialog | Part::Alert => Surface::filled(p.popup)
                .bordered(alpha(p.text, p.brightness.dark_or(0.16, 0.12)))
                .rounded(DIALOG_RADIUS)
                .shaded([
                    shadow(12.0, 40.0, 0.0, p.brightness.dark_or(0.50, 0.28)),
                    inner(1.0, 0.0, 0.0, alpha(WHITE, p.brightness.dark_or(0.10, 0.9))),
                ]),
            Part::ColumnHead => Surface::filled(Self::trace(p, state, 0.0))
                .bordered(line)
                .rounded(CONTROL_RADIUS)
                .inked(if chosen { p.text } else { p.text_secondary }),
        }
    }

    fn item(&self, form: ItemForm, standing: ItemStanding, p: &Palette) -> ItemSkin {
        let touched = standing.touched || standing.pressed;
        let row = self.selected_row(p, standing);
        let on_row = row.text_on();
        match (form, standing.chosen) {
            (ItemForm::Row, true) => ItemSkin {
                ground: Some(Surface::filled(row).cornered(standing.run.corners(CONTROL_RADIUS))),
                under: row,
                ink: on_row,
                quiet_ink: alpha(on_row, 0.82),
                plate: None,
                focus_line: None,
            },
            // The Finder's icons: a gray plate around the icon, the color behind the name alone.
            (ItemForm::Cell, true) => ItemSkin {
                ground: Some(
                    Surface::filled(alpha(p.text, share_of(p, share::ON) + if touched { 0.04 } else { 0.0 }))
                        .rounded(CELL_RADIUS),
                ),
                under: mix(p.content, p.text, share_of(p, share::ON)),
                ink: on_row,
                quiet_ink: p.text_secondary,
                plate: Some(row),
                focus_line: None,
            },
            (form, false) => ItemSkin {
                ground: touched.then(|| {
                    // A cell under the pointer is larger than a selected one's plate: it only hints.
                    let (hover, radius) = match form {
                        ItemForm::Row => (share_of(p, share::HOVER), CONTROL_RADIUS),
                        ItemForm::Cell => (share_of(p, share::HOVER) * 0.6, CELL_RADIUS),
                    };
                    let hint = if standing.pressed { share_of(p, share::PRESS) } else { hover };
                    Surface::filled(alpha(p.text, hint)).rounded(radius)
                }),
                under: if touched { mix(p.content, p.text, share_of(p, share::HOVER)) } else { p.content },
                ink: p.text,
                quiet_ink: p.text_secondary,
                plate: None,
                focus_line: Some(p.accent),
            },
        }
    }

    fn stage(&self, _: &Palette) -> Option<Stage> {
        None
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
            radii: Radii {
                control: CONTROL_RADIUS,
                overlay: POPUP_RADIUS,
                tab: ROUND,
                panel: CELL_RADIUS,
                pill: ROUND,
            },
            title_bar: TitleBarForm::Joined,
            window_frame: 0.0,
            buttons: WindowButtons::Own {
                caption: Caption {
                    button: v2(LIGHT, LIGHT),
                    close: v2(LIGHT, LIGHT),
                    place: CaptionPlace::AtStart,
                    marks: CaptionMarks::Symbols,
                    mark: 10.0,
                    gap: 8.0,
                    drop: 0.0,
                    end: 14.0,
                },
                corner: OwnCorner { close: v2(20.0, 20.0), place: CaptionPlace::AtEnd, inset: v2(7.0, 7.0) },
            },
            dialog: DialogForm {
                title_bar: 0.0,
                frame: 0.0,
                title: TitlePlace::Middle,
                behind: Behind::Dimmed,
                alert: Some(AlertForm { frame: 0.0, sign: None }),
                buttons: ButtonRow { gap: 8.0, order: ButtonOrder::ActionLast },
            },
            slider: SliderForm { knob: v2(SLIDER_KNOB.0, SLIDER_KNOB.1), groove: 4.0, shape: KnobShape::Plate },
            scroll: ScrollForm::Overlay(ScrollThumb { width: 5.0, active_width: 8.0, radius: ROUND }),
            progress: ProgressForm { height: 6.0, radius: 3.0 },
            tab: TabForm::Plate,
            titles: Titles {
                weight: FontWeight::BOLD,
                growth: 0.0,
                front_tab: FontWeight::MEDIUM,
                default_button: FontWeight::MEDIUM,
                line: Titles::LINE,
                below: 6.0,
            },
            pair_plate: PairPlate { head: 2.0, end: 0.0, foot: 2.0 },
            check: 16.0,
            tick: TickForm::USUAL,
            radio_dot: 6.0,
            // The shown place is told by its ground alone.
            place_mark: PlaceMark { width: 0.0, side_height: 0.0, page_height: 0.0, radius: 0.0 },
            rows: RowForm { list_inset: 1.0, side_margin: v2(6.0, 1.0), merged: true },
            menu: MenuForm { row_margin: 5.0, divider_margin: 12.0, framed: false },
            group: GroupForm::CARD,
            page_list: PageListForm::Card { inset: CARD_INSET },
            switch: SwitchForm::Track {
                track: v2(SWITCH_TRACK.0, SWITCH_TRACK.1),
                knob: v2(SWITCH_KNOB.0, SWITCH_KNOB.1),
                worded: false,
            },
            arrows: super::ArrowForm::Lines,
            in_effect: super::EffectMark::Accent,
            item_line: 0.0,
            focused_foot: 0.0,
            tool_button: TOOL_ROW,
            tool_rim: TOOL_RIM,
            tool_gap: 0.0,
            nav_gap: 8.0,
            bar_field: TOOL_ROW,
            push_button: CONTROL,
            strip_button: m::NEW_TAB_BUTTON,
            small_button: 24.0,
            field: CONTROL,
            field_line: None,
            head_boxes: false,
            head_inset: v2(1.0, 2.0),
            head_line_inset: 8.0,
            list_head: None,
            below_tab: 4.0,
            pane_gap: PANE_GAP,
        }
    }

    fn shows_activity(&self) -> bool {
        true
    }
}
