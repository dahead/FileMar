//! The look of Windows 8 on its desktop: a window in a strong color with everything square inside it, white grounds,
//! a faint slope on buttons, and pale blue plates with a sharp line where the pointer is and for what is selected.
//! Switches, sliders and page lists are those of its full-screen settings: solid blocks of the accent color with
//! black or white ends. The grays and the steps of blue are those measured in Windows 8.1; they give the lightness,
//! the theme gives the hue. Windows 8 had no dark desktop: dark themes follow its charms, built the same way.

use super::made::Made;
use super::shade::{alpha, around, ring, shadow};
use super::tint::{Step, gray, menu_button, settled, sky_turn, slope, tone};
use super::{
    Caption, CaptionMarks, CaptionPlace, DialogForm, DropMark, GroupForm, ItemForm, ItemSkin, ItemStanding, KnobShape,
    Look, MenuForm, OwnCorner, PageListForm, PairPlate, Part, PlaceMark, ProgressForm, Radii, Rounding, RowForm,
    ScrollForm, ScrollThumb, Sizes, SliderForm, SortMark, Stage, State, Surface, SwitchForm, TabForm, TickForm,
    TitleBarForm, TitlePlace, Titles, WindowButtons,
};
use crate::color::{Oklch, RgbaExt as _, hex, hex_alpha};
use crate::geom::{V2, v2};
use crate::theme::{Palette, metrics as m, mix};
use gpui::{BoxShadow, FontWeight, Rgba, px};

/// No fill.
const CLEAR: Rgba = hex_alpha(0, 0.0);
const WHITE: Rgba = hex(0xFFFFFF);
const BLACK: Rgba = hex(0x000000);
/// Width of every line.
const LINE: f32 = 1.0;
/// The colored frame around the window and around dialogs.
const FRAME: f32 = 7.0;
/// Height of a dialog's title bar, with the line above it.
const DIALOG_TITLE: f32 = 30.0;
/// Height of the buttons in the bars.
const TOOL_BUTTON: f32 = 28.0;
/// Height of push buttons, drop-downs and the fields in the bars.
const CONTROL: f32 = 26.0;
/// From this strength of color on a theme's own title bar gives the frame its hue, below it the accent does.
const COLORED_FROM: f32 = 0.045;
/// The least contrast of text on the frame, of quiet text there, and of quiet text on a plate.
const FRAME_CONTRAST: f32 = 7.0;
const FRAME_QUIET_CONTRAST: f32 = 4.5;
const PLATE_QUIET_CONTRAST: f32 = 4.5;

/// The red of the close button at rest, under the pointer and pressed.
const CLOSE: [Rgba; 3] = [hex(0xC75050), hex(0xE04343), hex(0x993D3D)];
/// The green of a progress bar.
const PROGRESS: Rgba = hex(0x06B025);

/// A plate: its fill and the line around it.
type Plate = (Step, Step);

thread_local! {
    static MADE: Made<Windows8> = Made::new();
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Windows8 {
    /// An inactive window has a gray frame.
    window_active: bool,
}

impl Windows8 {
    pub fn new(window_active: bool) -> Windows8 {
        Windows8 { window_active }
    }

    /// `colors` drawn in this look.
    pub fn palette(self, colors: &'static Palette) -> &'static Palette {
        MADE.with(|made| {
            made.palette(self, colors, |colors| Palette {
                window: self.frame(colors),
                layer: gray(colors, colors.layer, 0xF5F6F7, 0x262626),
                popup: gray(colors, colors.popup, 0xF1F1F1, 0x2B2B2B),
                divider: gray(colors, colors.divider, 0xDADBDC, 0x3F3F3F),
                ..*colors
            })
        })
    }

    /// The color of the window's frame.
    fn frame(self, colors: &Palette) -> Rgba {
        if !self.window_active {
            return hex(colors.brightness.dark_or(0x2D2D2D, 0xEBEBEB));
        }
        let own = Oklch::of(colors.window);
        let (lightness, strongest) = colors.brightness.dark_or((0.42, 0.10), (0.77, 0.105));
        if own.chroma >= COLORED_FROM {
            // A bold title bar stays as bold as the theme made it.
            return Oklch { lightness: own.lightness.min(0.86), ..own }.to_rgba();
        }
        let own = Oklch::of(colors.accent);
        let hue = own.hue + sky_turn(own.hue, lightness);
        Oklch { lightness, chroma: (own.chroma * 0.7).min(strongest), hue }.to_rgba()
    }

    /// Text on the frame.
    fn frame_ink(p: &Palette) -> Rgba {
        p.window.text_on().legible_on(p.window, FRAME_CONTRAST)
    }

    /// Quiet text on the frame: the tabs behind.
    fn frame_quiet_ink(p: &Palette) -> Rgba {
        mix(Self::frame_ink(p), p.window, 0.18).legible_on(p.window, FRAME_QUIET_CONTRAST)
    }

    /// The darker line around the frame.
    fn frame_edge(p: &Palette) -> Rgba {
        mix(p.window, BLACK, p.brightness.dark_or(0.45, 0.28))
    }

    /// The plate `day` (`night` in dark themes).
    fn plate(p: &Palette, day: Plate, night: Plate) -> Surface {
        let (fill, line) = p.brightness.dark_or(night, day);
        Surface::filled(tone(p, fill)).shaded([ring(tone(p, line), LINE)])
    }

    /// [`Self::plate`] on the ground of the files.
    fn list_plate(p: &Palette, (day_fill, day_line): Plate, (night_fill, night_line): Plate) -> Surface {
        Self::plate(p, (settled(p, day_fill), day_line), (settled(p, night_fill), night_line))
    }

    /// The plate under the pointer in the list.
    fn touched_plate(p: &Palette) -> Surface {
        Self::list_plate(p, ((0.960, 0.018, 0.0), (0.800, 0.085, 0.0)), ((0.290, 0.045, 0.0), (0.420, 0.070, 0.0)))
    }

    /// The plate of what is selected; `touched`: with the pointer over it.
    fn selected_plate(p: &Palette, touched: bool) -> Surface {
        if touched {
            Self::list_plate(p, ((0.900, 0.050, 0.0), (0.660, 0.130, 0.0)), ((0.430, 0.090, 0.0), (0.640, 0.120, 0.0)))
        } else {
            Self::list_plate(p, ((0.920, 0.040, 0.0), (0.700, 0.120, 0.0)), ((0.375, 0.080, 0.0), (0.580, 0.110, 0.0)))
        }
    }

    /// The plate of what is selected while something else has the keyboard.
    fn idle_plate(p: &Palette) -> Surface {
        Surface::filled(gray(p, p.layer, 0xF0F0F0, 0x333333)).shaded([ring(gray(p, p.layer, 0xD5D5D5, 0x505050), LINE)])
    }

    /// The faint slope and the line of a push button.
    fn button(p: &Palette, state: State) -> Surface {
        let blue = |top: Step, bottom: Step, line: Step| {
            Surface::filled(slope(tone(p, top), tone(p, bottom))).bordered(tone(p, line))
        };
        let night = |day, dark| p.brightness.dark_or(dark, day);
        let button = match state {
            State::Hovered => blue(
                night((0.965, 0.016, 0.0), (0.370, 0.030, 0.0)),
                night((0.915, 0.036, 0.0), (0.330, 0.045, 0.0)),
                night((0.750, 0.095, 0.0), (0.560, 0.100, 0.0)),
            ),
            State::Pressed | State::ChosenHovered => blue(
                night((0.930, 0.032, 0.0), (0.400, 0.085, 0.0)),
                night((0.875, 0.060, 0.0), (0.440, 0.095, 0.0)),
                night((0.680, 0.125, 0.0), (0.640, 0.120, 0.0)),
            ),
            State::Disabled => Surface::filled(gray(p, p.layer, 0xEFEFEF, 0x2A2A2A))
                .bordered(gray(p, p.layer, 0xD9D9D9, 0x3A3A3A))
                .inked(p.disabled_on(p.layer)),
            State::Rest | State::Chosen | State::Focused => {
                Surface::filled(slope(gray(p, p.layer, 0xF2F2F2, 0x3D3D3D), gray(p, p.layer, 0xE5E5E5, 0x353535)))
                    .bordered(if state == State::Focused {
                        tone(p, night((0.680, 0.125, 0.0), (0.640, 0.120, 0.0)))
                    } else {
                        gray(p, p.layer, 0xACACAC, 0x5E5E5E)
                    })
            }
        };
        button.rounded(0.0)
    }

    /// A button of the bars, flat until the pointer comes.
    fn tool(p: &Palette, state: State) -> Surface {
        match state {
            State::Rest | State::Focused => Surface::filled(CLEAR),
            State::Disabled => Surface::filled(CLEAR).inked(p.disabled_on(p.layer)),
            State::Hovered => {
                Self::plate(p, ((0.950, 0.014, 0.0), (0.845, 0.070, 0.0)), ((0.330, 0.030, 0.0), (0.450, 0.060, 0.0)))
            }
            State::Chosen => {
                Self::plate(p, ((0.915, 0.036, 0.0), (0.780, 0.085, 0.0)), ((0.360, 0.065, 0.0), (0.500, 0.090, 0.0)))
            }
            State::Pressed | State::ChosenHovered => {
                Self::plate(p, ((0.895, 0.046, 0.0), (0.700, 0.115, 0.0)), ((0.400, 0.080, 0.0), (0.580, 0.110, 0.0)))
            }
        }
        .rounded(0.0)
    }

    /// A sharp white field with a gray line.
    fn field(p: &Palette, state: State, line: Rgba) -> Surface {
        let line = match state {
            State::Focused => tone(p, p.brightness.dark_or((0.640, 0.120, 0.0), (0.680, 0.125, 0.0))),
            State::Hovered | State::ChosenHovered => {
                tone(p, p.brightness.dark_or((0.560, 0.100, 0.0), (0.750, 0.095, 0.0)))
            }
            State::Rest | State::Pressed | State::Chosen | State::Disabled => line,
        };
        Surface::filled(p.content).bordered(line).rounded(0.0)
    }

    /// The solid end of a switch or slider.
    fn block(p: &Palette) -> Rgba {
        p.brightness.dark_or(WHITE, hex(0x101010))
    }

    fn close(self, state: State) -> Surface {
        let [rest, hovered, pressed] = CLOSE;
        Surface::filled(match state {
            State::Hovered | State::ChosenHovered => hovered,
            State::Pressed => pressed,
            State::Rest | State::Chosen | State::Focused | State::Disabled if self.window_active => rest,
            State::Rest | State::Chosen | State::Focused | State::Disabled => hex(0xBCBCBC),
        })
        .inked(WHITE)
        .rounded(0.0)
    }
}

/// The small hard shadow of a menu, to the lower right.
fn menu_shadow(p: &Palette) -> BoxShadow {
    BoxShadow::new(px(2.0), px(2.0), alpha(BLACK, p.brightness.dark_or(0.6, 0.28)).into()).blur_radius(px(4.0))
}

impl Look for Windows8 {
    fn surface(&self, part: Part, state: State, p: &Palette) -> Surface {
        let chosen = matches!(state, State::Chosen | State::ChosenHovered);
        let on_frame = |share: f32| mix(p.window, WHITE, share);
        match part {
            Part::TabStrip => Surface::filled(p.window).bordered(alpha(Self::frame_ink(p), 0.25)),
            Part::WindowEdge => Surface::filled(CLEAR).bordered(Self::frame_edge(p)),
            Part::CaptionMinimize | Part::CaptionMaximize => Surface::filled(match state {
                State::Hovered | State::ChosenHovered => on_frame(p.brightness.dark_or(0.16, 0.35)),
                State::Pressed => mix(p.window, BLACK, 0.18),
                State::Rest | State::Chosen | State::Focused | State::Disabled => CLEAR,
            })
            .inked(Self::frame_ink(p)),
            Part::DialogMaximize => self.surface(Part::CaptionMaximize, state, p),
            Part::DialogTitle | Part::AlertTitle => {
                Surface::filled(p.window).bordered(Self::frame_edge(p)).inked(Self::frame_ink(p)).rounded(0.0)
            }
            Part::CaptionClose | Part::DialogClose => self.close(state),
            // The front tab and the bars below it are one white sheet; the commands lie on a gray ribbon in it.
            Part::Frame => Surface::filled(p.content),
            Part::Bar => Surface::filled(CLEAR).bordered(CLEAR),
            Part::CommandBar => Surface::filled(p.layer).shaded([
                BoxShadow::new(px(0.0), px(LINE), p.divider.into()).inset(),
                BoxShadow::new(px(0.0), px(-LINE), p.divider.into()).inset(),
            ]),
            Part::MenuTitle => Self::tool(p, state),
            Part::StatusBar => Surface::filled(p.content).bordered(CLEAR),
            Part::Sidebar => Surface::filled(p.content).bordered(p.divider),
            Part::Files | Part::SideColumn => Surface::filled(p.content).bordered(p.divider),
            Part::WindowBody | Part::ScrollTrack | Part::ScrollArrow | Part::ScrollBox => Surface::filled(CLEAR),
            Part::Separator => Surface::filled(p.divider),
            Part::Reflection => Surface::filled(CLEAR),
            Part::Shelf => Surface::filled(p.content),
            Part::Tab if chosen => Surface::filled(p.content).bordered(p.content).rounded(0.0).inked(p.text),
            Part::Tab | Part::StripButton => match state {
                State::Hovered | State::Pressed => {
                    Surface::filled(on_frame(p.brightness.dark_or(0.12, 0.30))).inked(Self::frame_ink(p))
                }
                State::Rest | State::Chosen | State::ChosenHovered | State::Focused | State::Disabled => {
                    Surface::filled(CLEAR).inked(Self::frame_quiet_ink(p))
                }
            }
            .rounded(0.0),
            Part::TabPair => Surface::filled(mix(p.window, BLACK, 0.10)).bordered(CLEAR),
            Part::HalfHead => Surface::filled(if chosen { p.layer } else { p.content }).bordered(p.divider),
            Part::ToolRow => Surface::filled(CLEAR),
            Part::ToolDivider => Surface::filled(p.divider),
            Part::ToolButton(_) => Self::tool(p, state),
            Part::BarField => Self::field(p, state, gray(p, p.layer, 0xD0D0D0, 0x4A4A4A)),
            Part::FieldButton => Self::tool(p, state),
            Part::Strip => Surface::filled(p.layer).bordered(p.divider),
            Part::Pill if chosen => Surface::filled(p.content).shaded([ring(p.divider, LINE)]).rounded(0.0),
            Part::Pill | Part::MenuEntry => {
                // Menus draw the border themselves.
                let plate = Self::tool(p, state);
                let line = p.brightness.dark_or((0.450, 0.060, 0.0), (0.780, 0.085, 0.0));
                if state == State::Hovered { plate.bordered(tone(p, line)) } else { plate }
            }
            Part::MenuButton => Surface::filled(menu_button(state, p)),
            Part::Chip => {
                let line = if chosen { CLEAR } else { p.divider };
                Self::tool(p, state).bordered(line)
            }
            Part::Button | Part::DropDown => Self::button(p, state),
            Part::DropDownEnd => Surface::filled(CLEAR).inked(p.text_secondary),
            Part::PrimaryButton | Part::ActionButton => {
                let button = Self::button(p, state);
                let line = tone(p, p.brightness.dark_or((0.640, 0.120, 0.0), (0.640, 0.155, 0.0)));
                button.bordered(line)
            }
            Part::IconButton if chosen => {
                let plate = Self::button(p, State::Pressed);
                plate.marked(p.text)
            }
            Part::IconButton => Self::button(p, state).marked(p.text_secondary),
            Part::CheckMark | Part::RadioRing => {
                Self::field(p, State::Rest, gray(p, p.layer, 0x707070, 0x9A9A9A)).marked(Self::block(p))
            }
            // An outline, a gap, and the colored block.
            Part::Switch => {
                let off = gray(p, p.layer, 0xA6A6A6, 0x5A5A5A);
                Surface::filled(if chosen { p.accent } else { off })
                    .bordered(gray(p, p.layer, 0xA3A3A3, 0x8A8A8A))
                    .rounded(0.0)
                    .shaded([ring(p.content, 2.0 * LINE)])
            }
            Part::SwitchKnob => Surface::filled(if state == State::Disabled {
                gray(p, p.layer, 0x8A8A8A, 0x8A8A8A)
            } else {
                Self::block(p)
            })
            .rounded(0.0),
            Part::Knob => Surface::filled(Self::block(p)).bordered(CLEAR).marked(CLEAR).rounded(0.0),
            Part::Groove => Surface::filled(gray(p, p.layer, 0xCACACA, 0x4A4A4A)).rounded(0.0),
            Part::GrooveFilled => Surface::filled(p.accent).rounded(0.0),
            Part::ProgressTrack => Surface::filled(gray(p, p.layer, 0xDCDCDC, 0x454545)).rounded(0.0),
            Part::ProgressDone => Surface::filled(PROGRESS).rounded(0.0),
            Part::Field => Self::field(p, state, gray(p, p.layer, 0xABADB3, 0x6A6A6A)),
            Part::Group => Surface::filled(p.content).bordered(gray(p, p.layer, 0xDCDCDC, 0x3F3F3F)).rounded(0.0),
            Part::SideEntry if chosen => Self::selected_plate(p, state == State::ChosenHovered).rounded(0.0),
            Part::SideEntry => match state {
                State::Hovered => Self::touched_plate(p),
                State::Pressed => Self::selected_plate(p, false),
                State::Rest | State::Chosen | State::ChosenHovered | State::Focused | State::Disabled => {
                    Surface::filled(CLEAR)
                }
            }
            .rounded(0.0),
            // A solid block, as in the list of the PC settings.
            Part::PageList => Surface::filled(CLEAR),
            Part::PageEntry if chosen => Surface::filled(p.accent).inked(p.accent.text_on()).marked(CLEAR).rounded(0.0),
            Part::PageEntry => match state {
                State::Hovered | State::Pressed => Surface::filled(mix(p.content, p.text, 0.09)),
                State::Rest | State::Chosen | State::ChosenHovered | State::Focused | State::Disabled => {
                    Surface::filled(CLEAR)
                }
            }
            .inked(p.text)
            .marked(CLEAR)
            .rounded(0.0),
            Part::Popup | Part::Tooltip => Surface::filled(p.popup)
                .bordered(gray(p, p.layer, 0xA0A0A0, 0x5E5E5E))
                .rounded(0.0)
                .shaded([menu_shadow(p)]),
            // A window of its own: the colored frame lies around it and takes no room.
            Part::Dialog | Part::Alert => Surface::filled(p.content).bordered(p.content).rounded(0.0).shaded([
                shadow(6.0, 22.0, FRAME, 0.35),
                around(Self::frame_edge(p), FRAME),
                around(p.window, FRAME - LINE),
            ]),
            Part::ColumnHead => match state {
                State::Hovered | State::ChosenHovered => {
                    Surface::filled(tone(p, p.brightness.dark_or((0.310, 0.040, 0.0), (0.935, 0.028, 0.0))))
                }
                State::Pressed => {
                    Surface::filled(tone(p, p.brightness.dark_or((0.360, 0.065, 0.0), (0.875, 0.055, 0.0))))
                }
                State::Rest | State::Chosen | State::Focused | State::Disabled => Surface::filled(p.content),
            }
            .bordered(gray(p, p.divider, 0xE2E3E4, 0x3A3A3A))
            .rounded(0.0),
        }
    }

    fn item(&self, _: ItemForm, standing: ItemStanding, p: &Palette) -> ItemSkin {
        let touched = standing.touched || standing.pressed;
        let plate = match (standing.chosen, standing.idle) {
            (true, true) => Some(Self::idle_plate(p)),
            (true, false) => Some(Self::selected_plate(p, touched)),
            (false, _) if touched => Some(Self::touched_plate(p)),
            (false, _) => None,
        };
        let under = plate.as_ref().map_or(p.content, |plate| Rgba::from(plate.solid_or(p.content)));
        ItemSkin {
            quiet_ink: plate
                .as_ref()
                .map_or(p.text_secondary, |_| p.text_secondary.legible_on(under, PLATE_QUIET_CONTRAST)),
            ground: plate.map(|plate| plate.rounded(0.0)),
            under,
            ink: p.text,
            plate: None,
            focus_line: Some(tone(p, p.brightness.dark_or((0.580, 0.110, 0.0), (0.700, 0.120, 0.0)))),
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
        DropMark::Triangle
    }

    fn sort_mark(&self) -> SortMark {
        SortMark::Above
    }

    fn sizes(&self) -> Sizes {
        Sizes {
            radii: Radii { control: 0.0, overlay: 0.0, tab: 0.0, panel: 0.0, pill: 0.0 },
            title_bar: TitleBarForm::Joined,
            window_frame: FRAME,
            buttons: WindowButtons::Own {
                caption: Caption {
                    button: v2(29.0, 20.0),
                    close: v2(45.0, 20.0),
                    place: CaptionPlace::AtEnd,
                    marks: CaptionMarks::Symbols,
                    mark: 12.0,
                    gap: 0.0,
                    drop: 0.0,
                    end: FRAME,
                },
                corner: OwnCorner {
                    close: v2(45.0, 20.0),
                    place: CaptionPlace::AtEnd,
                    inset: v2(0.0, LINE - DIALOG_TITLE),
                },
            },
            dialog: DialogForm {
                title_bar: DIALOG_TITLE,
                frame: FRAME,
                title: TitlePlace::Middle,
                behind: super::Behind::Dimmed,
                alert: None,
                buttons: super::ButtonRow::USUAL,
            },
            slider: SliderForm { knob: v2(11.0, 11.0), groove: 11.0, shape: KnobShape::Plate },
            scroll: ScrollForm::Overlay(ScrollThumb { width: 8.0, active_width: 10.0, radius: 0.0 }),
            progress: ProgressForm::THIN,
            tab: TabForm::Plate,
            titles: Titles {
                weight: FontWeight::NORMAL,
                growth: 3.0,
                front_tab: FontWeight::NORMAL,
                default_button: FontWeight::MEDIUM,
                line: Titles::LINE,
                below: 6.0,
            },
            // It ends with the front tab and stands on the bars like it.
            pair_plate: PairPlate { head: 2.0, end: 2.0, foot: 0.0 },
            check: 15.0,
            tick: TickForm::USUAL,
            radio_dot: 8.0,
            place_mark: PlaceMark { width: 3.0, side_height: 14.0, page_height: 16.0, radius: 2.0 },
            rows: RowForm::INSET,
            menu: MenuForm::INSET,
            group: GroupForm::CARD,
            page_list: PageListForm::Divided,
            switch: SwitchForm::Track {
                track: v2(50.0, m::SWITCH_HEIGHT),
                knob: v2(12.0, m::SWITCH_HEIGHT),
                worded: true,
            },
            arrows: super::ArrowForm::Lines,
            in_effect: super::EffectMark::Accent,
            item_line: LINE,
            focused_foot: LINE,
            tool_button: TOOL_BUTTON,
            tool_rim: 0.0,
            tool_gap: 1.0,
            nav_gap: 1.0,
            bar_field: CONTROL,
            push_button: CONTROL,
            strip_button: m::NEW_TAB_BUTTON,
            small_button: 24.0,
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
