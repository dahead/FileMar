//! The flat look: plain surfaces in the Fluent 2 / Windows 11 manner. A part's states differ by a trace of the text
//! or accent color on the ground it lies on.

use super::shade::{alpha, shadow};
use super::tint::menu_button;
use super::{
    Caption, CaptionMarks, CaptionPlace, DialogCorner, DropMark, GroupForm, ItemForm, ItemSkin, ItemStanding,
    KnobShape, Look, MenuForm, PageListForm, PairPlate, Part, PlaceMark, ProgressForm, Radii, Rounding, RowForm,
    ScrollForm, ScrollThumb, Sizes, SliderForm, SortMark, Stage, State, Surface, SwitchForm, TabForm, TickForm,
    TitleBarForm, TitlePlace, Titles,
};
use crate::color::{RgbaExt as _, SIGNAL_RED, hex, hex_alpha};
use crate::geom::v2;
use crate::theme::{Palette, metrics as m, mix};
use gpui::{BoxShadow, FontWeight, Rgba, px};

pub struct Flat;

/// Height of the buttons in the bars: they keep clear of the bars' edges.
const TOOL_BUTTON: f32 = 28.0;

/// The least contrast of the quiet text on a tinted list item.
const QUIET_CONTRAST: f32 = 5.5;

/// Corners of buttons, text fields and highlights.
const CONTROL_RADIUS: f32 = 4.0;
/// Corners of menus, tooltips and dialogs, and of tabs.
const OVERLAY_RADIUS: f32 = 8.0;
/// Corners that make anything fully round.
const ROUND: f32 = 100.0;
/// The knob of a switch.
const SWITCH_KNOB: f32 = 12.0;
const WHITE: Rgba = hex(0xFFFFFF);

/// No fill.
const CLEAR: Rgba = hex_alpha(0, 0.0);

/// A trace of the text color on `ground`: `hovered`, `pressed`, else `rest`; `None` paints nothing.
fn trace(ground: Rgba, state: State, rest: Option<f32>, hovered: f32, pressed: f32, p: &Palette) -> Rgba {
    let share = match state {
        State::Hovered | State::ChosenHovered => Some(hovered),
        State::Pressed => Some(pressed),
        State::Rest | State::Chosen | State::Focused | State::Disabled => rest,
    };
    share.map_or(CLEAR, |share| mix(ground, p.text, share))
}

/// The ground of the tabs: a step darker than the theme's on light grounds, where white has little to stand out from.
fn strip(p: &Palette) -> Rgba {
    p.brightness.dark_or(p.window, mix(p.window, p.text, 0.035))
}

/// The front tab: always lighter than the strip and than the group it may stand in.
fn front(p: &Palette) -> Rgba {
    p.brightness.dark_or(mix(p.layer, p.text, 0.08), p.content)
}

/// What a push button is made of: paper on light grounds, a lighter piece of the bars on dark ones.
fn raised(p: &Palette) -> Rgba {
    p.brightness.dark_or(mix(p.layer, p.text, 0.07), p.content)
}

/// The hairline above a sheet that lies on the bars' ground. A shadow, as it takes no room from the sheet.
fn upper_edge(p: &Palette) -> BoxShadow {
    BoxShadow::new(px(0.0), px(-1.0), p.divider.into())
}

/// The accent color with a trace of the text color under the pointer, of the content when pressed.
fn accent(state: State, p: &Palette) -> Rgba {
    match state {
        State::Hovered | State::ChosenHovered => mix(p.accent, p.text, 0.1),
        State::Pressed => mix(p.accent, p.content, 0.2),
        State::Rest | State::Chosen | State::Focused | State::Disabled => p.accent,
    }
}

impl Look for Flat {
    fn surface(&self, part: Part, state: State, p: &Palette) -> Surface {
        let chosen = matches!(state, State::Chosen | State::ChosenHovered);
        match part {
            Part::TabStrip => Surface::filled(strip(p)).bordered(p.divider),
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
            Part::Frame | Part::Bar | Part::CommandBar => Surface::filled(p.layer),
            Part::StatusBar => Surface::filled(p.layer).bordered(p.divider),
            // The navigation pane belongs to the bars; the files and their preview are sheets lying on them.
            Part::Sidebar => Surface::filled(p.layer).bordered(p.divider),
            Part::Files | Part::SideColumn => Surface::filled(p.content).bordered(p.divider).shaded([upper_edge(p)]),
            Part::WindowBody | Part::ScrollTrack | Part::ScrollArrow | Part::ScrollBox => Surface::filled(CLEAR),
            Part::Separator => Surface::filled(p.divider),
            Part::Reflection => Surface::filled(CLEAR),
            Part::Shelf => Surface::filled(p.layer),
            Part::Tab => match state {
                State::Chosen | State::ChosenHovered => {
                    Surface::filled(front(p)).bordered(p.divider).shaded([shadow(1.0, 2.0, 0.0, 0.07)])
                }
                State::Rest | State::Hovered | State::Pressed | State::Focused | State::Disabled => {
                    Surface::filled(trace(strip(p), state, None, 0.07, 0.07, p))
                }
            },
            Part::StripButton => Surface::filled(trace(strip(p), state, None, 0.09, 0.05, p)),
            Part::ToolDivider => Surface::filled(p.divider),
            Part::TabPair => {
                Surface::filled(mix(p.window, p.text, p.brightness.dark_or(0.045, 0.08))).bordered(p.divider)
            }
            Part::HalfHead => Surface::filled(if chosen { p.layer } else { p.window }).bordered(p.divider),
            Part::ToolRow => Surface::filled(CLEAR),
            Part::ToolButton(_) => match state {
                // Several are on all the time: the icon alone has the accent color, which else marks the selection.
                State::Chosen => Surface::filled(mix(p.layer, p.text, 0.08)).marked(p.accent),
                State::ChosenHovered => Surface::filled(mix(p.layer, p.text, 0.12)).marked(p.accent),
                State::Disabled => Surface::filled(CLEAR).inked(p.disabled_on(p.layer)),
                State::Rest | State::Hovered | State::Pressed | State::Focused => {
                    Surface::filled(trace(p.layer, state, None, 0.06, 0.10, p))
                }
            },
            Part::BarField => {
                let edge = if state == State::Focused { p.accent } else { mix(p.divider, p.text, 0.06) };
                Surface::filled(p.content).bordered(edge)
            }
            Part::Strip => Surface::filled(p.layer).bordered(p.divider),
            Part::Pill if chosen => Surface::filled(p.content),
            Part::Pill => Surface::filled(trace(p.layer, state, None, 0.08, 0.08, p)),
            Part::MenuEntry => Surface::filled(mix(p.popup, p.text, 0.08)),
            Part::MenuButton => Surface::filled(menu_button(state, p)),
            Part::Chip => {
                let ground = if chosen { mix(p.layer, p.accent, 0.14) } else { p.layer };
                let edge = if chosen { mix(p.layer, p.accent, 0.6) } else { p.divider };
                Surface::filled(trace(ground, state, Some(0.0), 0.06, 0.12, p)).bordered(edge)
            }
            Part::Button | Part::DropDown => {
                let edge = if state == State::Focused { p.accent } else { mix(p.divider, p.text, 0.12) };
                let button = Surface::filled(trace(raised(p), state, Some(0.0), 0.04, 0.09, p)).bordered(edge);
                match state {
                    State::Disabled => Surface::filled(CLEAR).bordered(p.divider).inked(p.disabled_on(p.layer)),
                    State::Pressed => button,
                    State::Rest | State::Hovered | State::Chosen | State::ChosenHovered | State::Focused => {
                        button.shaded([shadow(1.0, 2.0, 0.0, 0.06)])
                    }
                }
            }
            Part::DropDownEnd => Surface::filled(CLEAR).inked(p.text_secondary),
            Part::PrimaryButton | Part::ActionButton => {
                Surface::filled(accent(state, p)).bordered(p.accent).inked(p.on_accent())
            }
            Part::IconButton if chosen => {
                Surface::filled(mix(p.content, p.accent, 0.18)).bordered(p.accent).marked(p.accent)
            }
            Part::IconButton => Surface::filled(trace(p.layer, state, None, 0.06, 0.12, p))
                .bordered(mix(p.divider, p.text, 0.12))
                .marked(p.text_secondary),
            Part::CheckMark | Part::RadioRing if chosen => {
                Surface::filled(p.accent).bordered(p.accent).marked(p.on_accent())
            }
            Part::CheckMark | Part::RadioRing => Surface::filled(CLEAR).bordered(mix(p.divider, p.text, 0.35)),
            Part::Switch => match state {
                State::Chosen | State::ChosenHovered => {
                    Surface::filled(p.accent).bordered(p.accent).marked(p.on_accent())
                }
                State::Disabled => Surface::filled(CLEAR).bordered(p.text_tertiary).marked(p.text_tertiary),
                State::Rest | State::Hovered | State::Pressed | State::Focused => {
                    Surface::filled(CLEAR).bordered(mix(p.divider, p.text, 0.55)).marked(p.text_secondary)
                }
            },
            Part::SwitchKnob => Surface::filled(self.surface(Part::Switch, state, p).mark_or(p.text)),
            Part::Knob => Surface::filled(p.content).bordered(mix(p.divider, p.text, 0.2)).marked(p.accent),
            Part::Groove => Surface::filled(mix(p.layer, p.text, 0.25)),
            Part::ProgressTrack => Surface::filled(mix(p.layer, p.text, 0.15)),
            Part::GrooveFilled | Part::ProgressDone => Surface::filled(p.accent),
            Part::Field => Surface::filled(p.content).bordered(match state {
                State::Focused => p.accent,
                State::Rest
                | State::Hovered
                | State::Pressed
                | State::Chosen
                | State::ChosenHovered
                | State::Disabled => mix(p.divider, p.text, 0.15),
            }),
            Part::Group => Surface::filled(p.content).bordered(p.divider),
            Part::SideEntry if chosen => Surface::filled(mix(p.layer, p.text, 0.08)).marked(p.accent),
            Part::SideEntry => Surface::filled(trace(p.layer, state, None, 0.05, 0.08, p)),
            Part::PageList => Surface::filled(CLEAR),
            Part::PageEntry => match state {
                State::Chosen | State::ChosenHovered => {
                    Surface::filled(mix(p.layer, p.text, 0.07)).inked(p.text).marked(p.accent)
                }
                State::Rest | State::Hovered | State::Pressed | State::Focused | State::Disabled => {
                    Surface::filled(trace(p.layer, state, None, 0.04, 0.02, p)).inked(p.text_secondary)
                }
            },
            Part::Popup | Part::Tooltip => Surface::filled(p.popup)
                .bordered(mix(p.divider, p.text, 0.2))
                .shaded([shadow(8.0, 20.0, -4.0, 0.16), shadow(2.0, 5.0, -1.0, 0.08)]),
            Part::Dialog | Part::Alert => Surface::filled(p.popup)
                .bordered(mix(p.divider, p.text, 0.2))
                .shaded([shadow(24.0, 56.0, -12.0, 0.30), shadow(4.0, 12.0, -4.0, 0.12)]),
            Part::ColumnHead => Surface::filled(trace(p.content, state, Some(0.0), 0.05, 0.10, p))
                .bordered(p.divider)
                .rounded(CONTROL_RADIUS),
        }
    }

    fn item(&self, _: ItemForm, standing: ItemStanding, p: &Palette) -> ItemSkin {
        // The selection of the unfocused half of a split view is gray, like Explorer's inactive selection.
        let (base, share) = if standing.idle { (p.text, 0.6) } else { (p.accent, 1.0) };
        // Dark grounds swallow a tint: it takes more of the accent to stand out as much.
        let selected = p.brightness.dark_or(0.28, 0.20);
        let tint = match (standing.chosen, standing.touched) {
            (true, false) => Some(mix(p.content, base, selected * share)),
            (true, true) => Some(mix(p.content, base, (selected + 0.08) * share)),
            (false, true) => Some(mix(p.content, p.text, 0.06)),
            (false, false) => None,
        };
        let tint = if standing.pressed { tint.map(|c| mix(c, p.text, 0.05)) } else { tint };
        ItemSkin {
            ground: tint.map(|tint| Surface::filled(tint).rounded(CONTROL_RADIUS)),
            under: tint.unwrap_or(p.content),
            ink: p.text,
            quiet_ink: tint.map_or(p.text_secondary, |tint| p.text_secondary.legible_on(tint, QUIET_CONTRAST)),
            plate: None,
            focus_line: Some(p.accent),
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
        SortMark::AtLabel
    }

    fn sizes(&self) -> Sizes {
        Sizes {
            radii: Radii {
                control: CONTROL_RADIUS,
                overlay: OVERLAY_RADIUS,
                tab: OVERLAY_RADIUS,
                panel: 6.0,
                pill: ROUND,
            },
            title_bar: TitleBarForm::Joined,
            window_frame: 0.0,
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
            dialog: DialogCorner {
                close: v2(20.0, 20.0),
                place: CaptionPlace::AtEnd,
                inset: v2(4.0, 4.0),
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
            tool_rim: 0.0,
            tool_gap: 2.0,
            nav_gap: 2.0,
            bar_field: m::CONTROL_HEIGHT,
            push_button: m::CONTROL_HEIGHT,
            strip_button: m::NEW_TAB_BUTTON,
            small_button: 24.0,
            field: m::CONTROL_HEIGHT,
            field_line: None,
            head_boxes: false,
            head_inset: v2(1.0, 2.0),
            head_line_inset: 7.0,
            list_head: Some(Rounding::All(0.0)),
            below_tab: 3.0,
            pane_gap: 0.0,
        }
    }

    fn shows_activity(&self) -> bool {
        false
    }
}
