//! The look of Windows 10 as its guidelines for universal apps of 2015 draw it: a title bar in the full accent
//! color, flat gray panes beside a white page, no lines where a change of gray says it, solid blocks without edges
//! for buttons, frames two pixels thick for whatever takes input, and the accent color for all that is on. Corners
//! are square; only switches, sliders and radio buttons are round. The grays are those of its light and dark
//! resources; they give the lightness, the theme gives the hue.

use super::made::Made;
use super::shade::{alpha, around, ring, shadow};
use super::tint::{Step, gray, settled, tone};
use super::{
    Caption, CaptionMarks, CaptionPlace, DialogForm, DropMark, GroupForm, HeadPlace, ItemForm, ItemSkin, ItemStanding,
    KnobShape, Look, MenuForm, OwnCorner, PageListForm, PairPlate, Part, PlaceMark, ProgressForm, Radii, Rounding,
    RowForm, ScrollForm, ScrollThumb, Sizes, SliderForm, SortMark, Stage, State, Surface, SwitchForm, TabForm,
    TickForm, TitleBarForm, TitlePlace, Titles, WindowButtons,
};
use crate::color::{Oklch, RgbaExt as _, hex, hex_alpha};
use crate::geom::{V2, v2};
use crate::theme::{Palette, metrics as m, mix};
use gpui::{BoxShadow, FontWeight, Rgba, px};

/// No fill.
const CLEAR: Rgba = hex_alpha(0, 0.0);
const WHITE: Rgba = hex(0xFFFFFF);
const BLACK: Rgba = hex(0x000000);
/// Width of the frame around whatever takes input, and of the accent line below what is on.
const STROKE: f32 = 2.0;
/// Height of the buttons in the bars.
const TOOL_BUTTON: f32 = 32.0;
/// Height of push buttons, drop-downs and text fields.
const CONTROL: f32 = 32.0;
/// Height of the fields in the bars.
const BAR_FIELD: f32 = 30.0;
/// The buttons of a title bar without tabs.
const CAPTION: V2 = v2(46.0, 32.0);
/// The line around windows and dialogs.
const EDGE: f32 = 1.0;
/// Height of a dialog's title bar.
const DIALOG_TITLE: f32 = CAPTION.y;
/// From this strength of color on a theme's own title bar stays as it is, below it takes the accent color.
const COLORED_FROM: f32 = 0.045;
/// Below this strength of color a theme is gray and gets the measured grounds of Windows 10.
const GRAY_BELOW: f32 = 0.002;
/// The least contrast of the lines between panes and rows to the page.
const DIVIDER_CONTRAST: f32 = 1.38;
/// The least contrast of text on the title bar, of quiet text there, and of quiet text on a highlight.
const TITLE_CONTRAST: f32 = 7.0;
const TITLE_QUIET_CONTRAST: f32 = 4.5;
const QUIET_CONTRAST: f32 = 4.5;

/// The red of the close button under the pointer and pressed.
const CLOSE_HOVERED: Rgba = hex(0xE81123);
const CLOSE_PRESSED: Rgba = hex(0xF1707A);

/// How much of the text color lies over the ground in the grays of Windows 10's lists and controls.
mod share {
    /// Under the pointer in a bar, a menu or the navigation pane.
    pub(super) const TRACE: f32 = 0.06;
    /// Switched on or shown there.
    pub(super) const ON: f32 = 0.16;
    /// Under the pointer on the title bar and in a list's head.
    pub(super) const LOW: f32 = 0.10;
    /// Pressed there; a push button at rest.
    pub(super) const MEDIUM: f32 = 0.20;
    /// A pressed push button, the track of a slider.
    pub(super) const HIGH: f32 = 0.40;
    /// The frame of a text field, under the pointer, and of a check box.
    pub(super) const FRAME: f32 = 0.45;
    pub(super) const FRAME_HOVERED: f32 = 0.65;
    pub(super) const MARK: f32 = 0.80;
}

thread_local! {
    static MADE: Made<Windows10> = Made::new();
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Windows10 {
    /// An inactive window has a title bar without color.
    window_active: bool,
}

impl Windows10 {
    pub fn new(window_active: bool) -> Windows10 {
        Windows10 { window_active }
    }

    /// `colors` drawn in this look.
    pub fn palette(self, colors: &'static Palette) -> &'static Palette {
        MADE.with(|made| {
            made.palette(self, colors, |colors| Palette {
                window: self.title_bar(colors),
                layer: gray(colors, colors.layer, 0xF2F2F2, 0x1F1F1F),
                content: if Oklch::of(colors.content).chroma < GRAY_BELOW {
                    colors.brightness.dark_or(BLACK, WHITE)
                } else {
                    colors.content
                },
                popup: gray(colors, colors.popup, 0xF2F2F2, 0x2B2B2B),
                divider: if stark(colors) {
                    colors.divider
                } else {
                    gray(colors, colors.divider, 0xD9D9D9, 0x3A3A3A).legible_on(colors.content, DIVIDER_CONTRAST)
                },
                ..*colors
            })
        })
    }

    /// The color of the title bar.
    fn title_bar(self, colors: &Palette) -> Rgba {
        /// The lightest and strongest a title bar gets in dark themes, whose accent colors shine: white is just
        /// legible on it.
        const NIGHT: (f32, f32) = (0.54, 0.15);
        /// The hues, in degrees, that turn to mud when they are darkened: they stay as bright as they are.
        const MUDDY: std::ops::Range<f32> = 45.0..125.0;
        if !self.window_active {
            return gray(colors, colors.layer, 0xDADADA, 0x101010);
        }
        if Oklch::of(colors.window).chroma >= COLORED_FROM {
            return colors.window;
        }
        let accent = Oklch::of(colors.accent);
        if stark(colors) || MUDDY.contains(&accent.hue.to_degrees().rem_euclid(360.0)) {
            return colors.accent;
        }
        colors
            .brightness
            .dark_or(
                Oklch { lightness: accent.lightness.min(NIGHT.0), chroma: accent.chroma.min(NIGHT.1), ..accent },
                accent,
            )
            .to_rgba()
    }

    /// Text on the title bar.
    fn title_ink(self, p: &Palette) -> Rgba {
        if self.window_active {
            p.window.text_on().legible_on(p.window, TITLE_CONTRAST)
        } else {
            p.text_secondary.legible_on(p.window, TITLE_QUIET_CONTRAST)
        }
    }

    /// The plate under the tabs of a split view: a step from the title bar.
    fn pair_plate(self, p: &Palette) -> Rgba {
        /// How far the plate goes towards black, and towards the letters where the bar is nearly black.
        const DARKER: f32 = 0.16;
        const LIGHTER: f32 = 0.18;
        if !self.window_active && p.brightness.dark_or(true, false) {
            mix(p.window, self.title_ink(p), LIGHTER)
        } else {
            mix(p.window, BLACK, DARKER)
        }
    }

    /// Quiet text on the title bar: the tabs behind.
    fn title_quiet_ink(self, p: &Palette) -> Rgba {
        mix(self.title_ink(p), p.window, 0.12)
            .legible_on(p.window, TITLE_QUIET_CONTRAST)
            .legible_on(self.pair_plate(p), TITLE_QUIET_CONTRAST)
    }

    /// The fill of a flat thing on `ground` in `state`: nothing at rest.
    fn touch(ground: Rgba, state: State, p: &Palette) -> Rgba {
        match state {
            State::Rest | State::Focused | State::Disabled => CLEAR,
            State::Hovered => mix(ground, p.text, share::TRACE),
            State::Chosen => mix(ground, p.text, share::ON),
            State::Pressed | State::ChosenHovered => mix(ground, p.text, share::MEDIUM),
        }
    }

    /// A toggle on `ground`: darker with a line in the accent color below it while it is on, as on the taskbar.
    fn toggle(ground: Rgba, state: State, p: &Palette) -> Surface {
        let toggle = Surface::filled(Self::touch(ground, state, p)).rounded(0.0);
        match state {
            State::Chosen | State::ChosenHovered => toggle.shaded([underline(p)]),
            State::Rest | State::Hovered | State::Pressed | State::Focused | State::Disabled => toggle,
        }
    }

    /// The line around the window and its dialogs.
    fn edge(self, p: &Palette) -> Rgba {
        if self.window_active { p.window } else { p.brightness.dark_or(hex(0x434343), hex(0xAAAAAA)) }
    }

    /// The ground of a dialog: the page's white, and in dark themes a gray that stands out from the black page.
    fn sheet(p: &Palette) -> Rgba {
        p.brightness.dark_or(p.layer, p.content)
    }

    /// The accent color at the step `day` (`night` in dark themes, as measured on black) on the page.
    fn on_page(p: &Palette, day: Step, night: Step) -> Rgba {
        /// The lightness up to which a dark page counts as black.
        const BLACKISH: f32 = 0.18;
        let above = (Oklch::of(p.content).lightness - BLACKISH).max(0.0);
        let (lightness, strength, turn) = night;
        tone(p, p.brightness.dark_or((lightness + above, strength, turn), settled(p, day)))
    }

    /// A push button: a solid block, framed only under the pointer.
    fn button(p: &Palette, state: State, block: Rgba, ink: Rgba) -> Surface {
        let block_on = |share: f32| mix(block, ink, share);
        let button = match state {
            State::Rest | State::Chosen | State::Focused => Surface::filled(block).bordered(CLEAR),
            State::Hovered | State::ChosenHovered => {
                Surface::filled(block).bordered(CLEAR).shaded([ring(block_on(share::HIGH), STROKE)])
            }
            State::Pressed => Surface::filled(block_on(share::MEDIUM)).bordered(CLEAR),
            State::Disabled => Surface::filled(mix(Self::sheet(p), p.text, share::LOW)).bordered(CLEAR),
        };
        button.inked(if state == State::Disabled { p.disabled_on(p.layer) } else { ink }).rounded(0.0)
    }

    /// Something that takes input: the page's ground in a thick frame.
    fn field(p: &Palette, state: State) -> Surface {
        let line = match state {
            State::Focused => p.accent,
            State::Rest | State::Pressed | State::Chosen if stark(p) => p.divider,
            State::Hovered | State::ChosenHovered => mix(p.content, p.text, share::FRAME_HOVERED),
            State::Rest | State::Pressed | State::Chosen => mix(p.content, p.text, share::FRAME),
            State::Disabled => mix(p.content, p.text, share::MEDIUM),
        };
        Surface::filled(p.content).bordered(line).shaded([ring(line, STROKE)]).rounded(0.0)
    }

    /// The box or ring that shows whether something is on, filled with `on` then.
    fn tick(p: &Palette, state: State, on: Rgba) -> Surface {
        let (fill, line) = match state {
            State::Chosen | State::ChosenHovered => (on, p.accent),
            State::Disabled => (CLEAR, p.disabled_on(p.content)),
            State::Rest | State::Hovered | State::Pressed | State::Focused => {
                (CLEAR, mix(p.content, p.text, share::MARK))
            }
        };
        Surface::filled(fill).bordered(line).shaded([ring(line, STROKE)])
    }
}

/// Whether the theme draws hard lines: then they stay as they are, and what is chosen is filled with the accent color.
fn stark(p: &Palette) -> bool {
    /// From this contrast to the page on a line is a hard one.
    const HARD: f32 = 4.0;
    p.divider.contrast(p.content) >= HARD
}

/// The accent line below what is on or in front, as under the running programs of the taskbar.
fn underline(p: &Palette) -> BoxShadow {
    BoxShadow::new(px(0.0), px(-STROKE), p.accent.into()).inset()
}

impl Look for Windows10 {
    fn surface(&self, part: Part, state: State, p: &Palette) -> Surface {
        let chosen = matches!(state, State::Chosen | State::ChosenHovered);
        match part {
            Part::TabStrip => Surface::filled(p.window).bordered(alpha(self.title_ink(p), 0.30)),
            Part::WindowEdge => Surface::filled(CLEAR).bordered(self.edge(p)),
            Part::CaptionMinimize | Part::CaptionMaximize => {
                let ink = self.title_ink(p);
                Surface::filled(match state {
                    State::Hovered | State::ChosenHovered => mix(p.window, ink, share::LOW),
                    State::Pressed => mix(p.window, ink, share::MEDIUM),
                    State::Rest | State::Chosen | State::Focused | State::Disabled => CLEAR,
                })
                .inked(ink)
            }
            Part::CaptionClose => match state {
                State::Hovered | State::ChosenHovered => Surface::filled(CLOSE_HOVERED).inked(WHITE),
                State::Pressed => Surface::filled(CLOSE_PRESSED).inked(BLACK),
                State::Rest | State::Chosen | State::Focused | State::Disabled => {
                    Surface::filled(CLEAR).inked(self.title_ink(p))
                }
            },
            // A dialog is a window: its title bar has the window's color.
            Part::DialogTitle | Part::AlertTitle => {
                Surface::filled(p.window).bordered(p.window).inked(self.title_ink(p)).rounded(0.0)
            }
            Part::DialogMaximize => self.surface(Part::CaptionMaximize, state, p).rounded(0.0),
            Part::DialogClose => self.surface(Part::CaptionClose, state, p).rounded(0.0),
            // The front tab, the bars and the navigation pane are one gray sheet, the files a white page in it.
            Part::Frame => Surface::filled(p.layer),
            Part::Bar => Surface::filled(CLEAR).bordered(CLEAR),
            Part::CommandBar => Surface::filled(CLEAR),
            Part::MenuTitle => Surface::filled(Self::touch(p.layer, state, p)).rounded(0.0),
            Part::StatusBar => Surface::filled(p.layer).bordered(CLEAR),
            Part::Sidebar => Surface::filled(p.layer).bordered(CLEAR),
            Part::Files => Surface::filled(p.content).bordered(p.divider),
            Part::SideColumn => Surface::filled(p.content).bordered(p.divider),
            Part::WindowBody | Part::ScrollTrack | Part::ScrollArrow | Part::ScrollBox => Surface::filled(CLEAR),
            Part::Separator => Surface::filled(p.divider),
            Part::Reflection => Surface::filled(CLEAR),
            Part::Shelf => Surface::filled(p.layer),
            Part::Tab if chosen => Surface::filled(p.layer).bordered(p.layer).rounded(0.0).inked(p.text),
            Part::Tab | Part::StripButton => match state {
                State::Hovered | State::Pressed => {
                    Surface::filled(mix(p.window, self.title_ink(p), share::MEDIUM)).inked(self.title_ink(p))
                }
                State::Rest | State::Chosen | State::ChosenHovered | State::Focused | State::Disabled => {
                    Surface::filled(CLEAR).inked(self.title_quiet_ink(p))
                }
            }
            .rounded(0.0),
            Part::TabPair => Surface::filled(self.pair_plate(p)).bordered(CLEAR),
            Part::HalfHead => Surface::filled(p.layer).bordered(p.divider),
            Part::ToolRow => Surface::filled(CLEAR),
            Part::ToolDivider => Surface::filled(p.divider_on(p.layer)),
            Part::ToolButton(_) => {
                let button = Self::toggle(p.layer, state, p);
                if state == State::Disabled { button.inked(p.disabled_on(p.layer)) } else { button }
            }
            Part::BarField => {
                let line = match state {
                    State::Focused => p.accent,
                    State::Hovered | State::ChosenHovered => mix(p.layer, p.text, share::HIGH),
                    State::Rest | State::Pressed | State::Chosen | State::Disabled => {
                        mix(p.layer, p.text, share::MEDIUM)
                    }
                };
                Surface::filled(p.content).bordered(line).rounded(0.0)
            }
            Part::FieldButton => Surface::filled(Self::touch(p.content, state, p)).rounded(0.0),
            Part::Strip => Surface::filled(p.layer).bordered(p.divider),
            Part::Pill if chosen => Surface::filled(p.content).shaded([underline(p)]).rounded(0.0),
            Part::Pill => Surface::filled(Self::touch(p.layer, state, p)).rounded(0.0),
            Part::MenuEntry => Surface::filled(Self::touch(p.popup, state, p)).rounded(0.0),
            Part::MenuButton => {
                let share = if state == State::Rest { share::MEDIUM } else { share::HIGH };
                Surface::filled(mix(p.popup, p.text, share)).rounded(0.0)
            }
            Part::Chip if chosen => Self::button(p, state, p.accent, p.accent.text_on()),
            Part::Chip => Self::button(p, state, mix(p.layer, p.text, share::LOW), p.text),
            Part::Button => Self::button(p, state, mix(Self::sheet(p), p.text, share::MEDIUM), p.text),
            Part::PrimaryButton | Part::ActionButton => Self::button(p, state, p.accent, p.accent.text_on()),
            Part::DropDown => Self::field(p, state),
            Part::DropDownEnd => Surface::filled(CLEAR).inked(p.text),
            Part::IconButton => Self::toggle(Self::sheet(p), state, p).bordered(CLEAR).marked(p.text),
            Part::CheckMark => Self::tick(p, state, p.accent).marked(p.accent.text_on()).rounded(0.0),
            Part::RadioRing => Self::tick(p, state, CLEAR).marked(mix(p.content, p.text, share::MARK)),
            Part::Switch => Self::tick(p, state, p.accent),
            Part::SwitchKnob => Surface::filled(match state {
                State::Chosen | State::ChosenHovered => p.accent.text_on(),
                State::Disabled => p.disabled_on(p.content),
                State::Rest | State::Hovered | State::Pressed | State::Focused => mix(p.content, p.text, share::MARK),
            }),
            Part::Knob => Surface::filled(p.accent).bordered(CLEAR).marked(CLEAR),
            Part::Groove => Surface::filled(mix(p.content, p.text, share::HIGH)).rounded(0.0),
            Part::ProgressTrack => Surface::filled(mix(p.layer, p.text, share::MEDIUM)).rounded(0.0),
            Part::GrooveFilled | Part::ProgressDone => Surface::filled(p.accent).rounded(0.0),
            Part::Field => Self::field(p, state),
            Part::Group => Surface::filled(CLEAR).bordered(CLEAR).rounded(0.0),
            Part::SideEntry if chosen => Surface::filled(Self::touch(p.layer, state, p)).marked(p.accent).rounded(0.0),
            Part::SideEntry => Surface::filled(Self::touch(p.layer, state, p)).rounded(0.0),
            Part::PageList => Surface::filled(p.popup),
            Part::PageEntry => {
                let entry = Surface::filled(Self::touch(p.popup, state, p)).inked(p.text).rounded(0.0);
                if chosen { entry.marked(p.accent) } else { entry }
            }
            Part::Popup | Part::Tooltip => Surface::filled(p.popup)
                .bordered(if stark(p) { p.divider } else { mix(p.popup, p.text, share::MEDIUM) })
                .rounded(0.0)
                .shaded([shadow(4.0, 12.0, -2.0, p.brightness.dark_or(0.6, 0.22))]),
            Part::Dialog | Part::Alert => Surface::filled(Self::sheet(p))
                .bordered(Self::sheet(p))
                .rounded(0.0)
                .shaded([shadow(8.0, 24.0, 0.0, p.brightness.dark_or(0.6, 0.25)), around(self.edge(p), EDGE)]),
            Part::ColumnHead => Surface::filled(match state {
                State::Hovered | State::ChosenHovered => mix(p.content, p.text, share::LOW),
                State::Pressed => mix(p.content, p.text, share::MEDIUM),
                State::Rest | State::Chosen | State::Focused | State::Disabled => p.content,
            })
            .bordered(p.divider)
            .rounded(0.0),
        }
    }

    fn item(&self, _: ItemForm, standing: ItemStanding, p: &Palette) -> ItemSkin {
        let accent = |day, night| Self::on_page(p, day, night);
        let touched = standing.touched || standing.pressed;
        let resting = standing.idle || (!self.window_active && !touched);
        if standing.chosen && !resting && stark(p) {
            let ink = p.accent.text_on();
            return ItemSkin {
                ground: Some(Surface::filled(p.accent).rounded(0.0)),
                under: p.accent,
                ink,
                quiet_ink: ink,
                plate: None,
                focus_line: Some(p.text),
            };
        }
        let fill = match (standing.chosen, resting) {
            (true, true) => Some(mix(p.content, p.text, 0.15)),
            (true, false) if touched => Some(accent((0.875, 0.070, 0.0), (0.460, 0.100, 0.0))),
            (true, false) => Some(accent((0.910, 0.048, 0.0), (0.390, 0.090, 0.0))),
            (false, _) if touched => Some(accent((0.960, 0.020, 0.0), (0.270, 0.025, 0.0))),
            (false, _) => None,
        };
        ItemSkin {
            ground: fill.map(|fill| Surface::filled(fill).rounded(0.0)),
            under: fill.unwrap_or(p.content),
            ink: p.text,
            quiet_ink: fill.map_or(p.text_secondary, |fill| p.text_secondary.legible_on(fill, QUIET_CONTRAST)),
            plate: None,
            focus_line: Some(tone(p, p.brightness.dark_or((0.640, 0.120, 0.0), (0.720, 0.120, 0.0)))),
        }
    }

    fn stage(&self, _: &Palette) -> Option<Stage> {
        None
    }

    fn pane_ground(&self, p: &Palette) -> Rgba {
        p.content
    }

    fn focus_line(&self, p: &Palette) -> Rgba {
        p.text
    }

    fn drop_mark(&self) -> DropMark {
        DropMark::Down
    }

    fn sort_mark(&self) -> SortMark {
        SortMark::Above
    }

    fn sizes(&self) -> Sizes {
        Sizes {
            radii: Radii { control: 0.0, overlay: 0.0, tab: 0.0, panel: 0.0, pill: 0.0 },
            title_bar: TitleBarForm::Joined,
            window_frame: 0.0,
            // As high as the bar, so that their glyphs stand on the line of the tabs.
            buttons: WindowButtons::Own {
                caption: Caption {
                    button: v2(CAPTION.x, m::TITLE_BAR_HEIGHT),
                    close: v2(CAPTION.x, m::TITLE_BAR_HEIGHT),
                    place: CaptionPlace::AtEnd,
                    marks: CaptionMarks::Symbols,
                    mark: 12.0,
                    gap: 0.0,
                    drop: m::TAB_TOP_GAP / 2.0,
                    end: 0.0,
                },
                corner: OwnCorner { close: CAPTION, place: CaptionPlace::AtEnd, inset: v2(0.0, EDGE - DIALOG_TITLE) },
            },
            dialog: DialogForm {
                title_bar: DIALOG_TITLE,
                frame: EDGE,
                title: TitlePlace::Start,
                behind: super::Behind::Dimmed,
                alert: None,
                buttons: super::ButtonRow::USUAL,
            },
            slider: SliderForm { knob: v2(8.0, 24.0), groove: STROKE, shape: KnobShape::Plate },
            scroll: ScrollForm::Overlay(ScrollThumb { width: 2.0, active_width: 10.0, radius: 0.0 }),
            progress: ProgressForm::THIN,
            tab: TabForm::Plate,
            titles: Titles {
                weight: FontWeight(350.0),
                growth: 4.0,
                front_tab: FontWeight::NORMAL,
                default_button: FontWeight::NORMAL,
                line: 34.0 / 24.0,
                below: 8.0,
            },
            pair_plate: PairPlate { head: m::TAB_TOP_GAP, end: 2.0, foot: 0.0 },
            check: 20.0,
            tick: TickForm { scale: 1.5, line: 1.5 },
            radio_dot: 10.0,
            place_mark: PlaceMark { width: 4.0, side_height: 26.0, page_height: 36.0, radius: 0.0 },
            rows: RowForm { list_inset: 0.0, side_margin: V2::ZERO, merged: false },
            menu: MenuForm { row_margin: 0.0, divider_margin: 12.0, framed: false },
            group: GroupForm {
                border: 0.0,
                inset: 0.0,
                ruled: false,
                head_size: 20.0,
                head_weight: FontWeight::NORMAL,
                below_title: m::SETTINGS_SPACE_L,
                head: HeadPlace::Above,
            },
            page_list: PageListForm::Pane,
            switch: SwitchForm::Track { track: v2(44.0, m::SWITCH_HEIGHT), knob: v2(10.0, 10.0), worded: true },
            arrows: super::ArrowForm::Lines,
            in_effect: super::EffectMark::Accent,
            item_line: 0.0,
            focused_foot: STROKE,
            tool_button: TOOL_BUTTON,
            tool_rim: 0.0,
            tool_gap: 2.0,
            nav_gap: 0.0,
            bar_field: BAR_FIELD,
            push_button: CONTROL,
            strip_button: m::NEW_TAB_BUTTON,
            small_button: 28.0,
            field: CONTROL,
            field_line: None,
            head_boxes: false,
            head_inset: V2::ZERO,
            head_line_inset: 0.0,
            list_head: Some(Rounding::All(0.0)),
            below_tab: 0.0,
            pane_gap: 0.0,
        }
    }

    fn shows_activity(&self) -> bool {
        true
    }
}
