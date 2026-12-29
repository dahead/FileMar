//! The look of Mac OS 8, "Platinum": gray plates cut by hard light from the upper left, every one in a black line, a
//! title bar with pinstripes between small boxes, riders of file folders as tabs, scroll bars with arrows and a
//! colored box, and the accent color only where something can be moved or is chosen. Nothing answers to the pointer
//! before it is pressed, as on the Mac of 1997. The grays are those measured in Apple's pictures; they give the
//! lightness, the theme gives the hue. Mac OS 8 had no dark appearance: dark themes are cut from darker plates by the
//! same light.

use super::made::Made;
use super::shade::{around, ring};
use super::tint::{Step, accent, gray, settled, slope};
use super::{
    AlertForm, AlertSign, ArrowForm, Behind, ButtonOrder, ButtonRow, Caption, CaptionMarks, CaptionPlace, DialogForm,
    DropMark, EffectMark, GroupForm, HeadPlace, ItemForm, ItemSkin, ItemStanding, KnobShape, ListSheet, Look, MenuForm,
    OwnCorner, PageListForm, PairPlate, Part, Pinstripes, PlaceMark, ProgressForm, Radii, Rounding, RowForm,
    ScrollForm, Sizes, SliderForm, SortMark, Stage, State, Surface, SwitchForm, TabForm, TickForm, TitleBarForm,
    TitlePlace, Titles, WindowButtons,
};
use crate::color::{RgbaExt as _, hex, hex_alpha};
use crate::geom::{V2, v2};
use crate::theme::{Palette, metrics as m, mix};
use gpui::{BoxShadow, FontWeight, Rgba, px};

/// No fill.
const CLEAR: Rgba = hex_alpha(0, 0.0);
const WHITE: Rgba = hex(0xFFFFFF);
const BLACK: Rgba = hex(0x000000);
/// Width of every line.
const LINE: f32 = 1.0;
/// The frame around the window and around dialogs, with its outline.
const FRAME: f32 = 6.0;
/// The edge around an alert, with its outline.
const ALERT_FRAME: f32 = 2.0;
/// Height of a title bar.
const TITLE_BAR: f32 = 22.0;
/// Side of the boxes in a title bar.
const CAPTION: f32 = 13.0;
/// The corners of push buttons.
const BUTTON_RADIUS: f32 = 3.0;
/// The ring around the default button.
const DEFAULT_RING: f32 = 3.0;
/// How far quiet text sinks into the gray of a window that is not in front.
const QUIET_BEHIND: f32 = 0.35;
/// The least contrast of quiet text.
const QUIET_CONTRAST: f32 = 4.5;

thread_local! {
    static MADE: Made<MacOs8> = Made::new();
}

/// The grays the plates are cut from, from dark to light.
#[derive(Clone, Copy)]
enum Gray {
    /// The line around everything.
    Outline,
    /// A pressed plate.
    Pressed,
    /// The deepest shade beside an outline.
    Deep,
    /// The shade of a raised plate, the light of a hollow one.
    Shade,
    /// Lines that divide.
    Rule,
    /// The far side of a plate; the bed of a channel.
    Dim,
    /// The window's frame and title bar.
    Frame,
    /// The face of a plate, and dialogs.
    Face,
    /// The bars and lists.
    Pane,
    /// The rows of a list.
    Sheet,
    /// The light along the upper left edge.
    Light,
    /// The line between two rows of a list.
    RowLine,
    /// The sorted column of a list.
    Sorted,
    /// What a menu or window throws on what lies below.
    Shadow,
}

impl Gray {
    fn of(self, p: &Palette) -> Rgba {
        let (day, night) = match self {
            Gray::Outline => (0x000000, 0x0A0A0A),
            Gray::Pressed => (0x666666, 0x222222),
            Gray::Deep => (0x777777, 0x1C1C1C),
            Gray::Shade => (0x999999, 0x262626),
            Gray::Rule => (0x888888, 0x2A2A2A),
            Gray::Dim => (0xAAAAAA, 0x303030),
            Gray::Frame => (0xCCCCCC, 0x3C3C3C),
            Gray::Face => (0xDDDDDD, 0x474747),
            Gray::Pane => (0xE6E6E6, 0x414141),
            Gray::Sheet => (0xF1F1F1, 0x2B2B2B),
            Gray::Light => (0xFFFFFF, 0x6A6A6A),
            Gray::RowLine => (0xFFFFFF, 0x3A3A3A),
            Gray::Sorted => (0xE6E6E6, 0x232323),
            Gray::Shadow => (0x222222, 0x000000),
        };
        gray(p, p.layer, day, night)
    }
}

/// The reds of an alert's frame, by day and by night, whatever the theme.
#[derive(Clone, Copy)]
enum Red {
    /// The face of its title bar.
    Face,
    /// The edge turned to the light.
    Edge,
    /// The dark stripes and the edge turned away from the light.
    Deep,
    /// The light stripes.
    Light,
}

impl Red {
    fn of(self, p: &Palette) -> Rgba {
        let (day, night) = match self {
            Red::Face => (0xFED6D5, 0x5C2B2A),
            Red::Edge => (0xFDABA9, 0x8A4442),
            Red::Deep => (0xFC7D78, 0x3A1716),
            Red::Light => (0xFFFFFF, 0x94504E),
        };
        p.brightness.dark_or(hex(night), hex(day))
    }
}

/// The steps of the accent color.
mod step {
    use super::Step;

    /// What can be moved: its light, its face and its shade, by day and by night.
    pub(super) const LIGHT: [Step; 2] = [(0.900, 0.055, 0.0), (0.720, 0.090, 0.0)];
    pub(super) const FACE: [Step; 2] = [(0.785, 0.110, 0.0), (0.560, 0.110, 0.0)];
    pub(super) const SHADE: [Step; 2] = [(0.620, 0.145, 0.0), (0.400, 0.110, 0.0)];
    /// The dark lines of a grip.
    pub(super) const GRIP: [Step; 2] = [(0.440, 0.150, 0.0), (0.300, 0.090, 0.0)];
    /// The bar over the entry of a menu.
    pub(super) const MENU: [Step; 2] = [(0.365, 0.120, 0.0), (0.520, 0.130, 0.0)];
    /// What is selected in a list.
    pub(super) const SELECTED: [Step; 2] = [(0.850, 0.075, 0.0), (0.420, 0.090, 0.0)];
    /// The ring around what has the keyboard.
    pub(super) const FOCUS: [Step; 2] = [(0.660, 0.140, 0.0), (0.640, 0.130, 0.0)];
}

/// `[day, night]` of the accent color.
fn tint(p: &Palette, [day, night]: [Step; 2]) -> Rgba {
    accent(p, p.brightness.dark_or(night, day))
}

/// Light or shade inside along the upper and left edge, `depth` pixels wide.
fn upper_left(color: Rgba, depth: f32) -> BoxShadow {
    BoxShadow::new(px(depth), px(depth), color.into()).inset()
}

/// The same along the lower and right edge.
fn lower_right(color: Rgba, depth: f32) -> BoxShadow {
    BoxShadow::new(px(-depth), px(-depth), color.into()).inset()
}

/// The edge of a plate or hollow, from the outside to the inside.
struct Cut {
    upper_left: [Gray; 2],
    lower_right: [Gray; 2],
}

impl Cut {
    /// The lines of the edge; `border`: the width of the plate's own line, which lies over what is painted there.
    fn lines(self, border: f32, p: &Palette) -> [BoxShadow; 4] {
        let ([upper, inner_upper], [lower, inner_lower]) = (self.upper_left, self.lower_right);
        [
            upper_left(inner_upper.of(p), border + 2.0 * LINE),
            lower_right(inner_lower.of(p), border + 2.0 * LINE),
            upper_left(upper.of(p), border + LINE),
            lower_right(lower.of(p), border + LINE),
        ]
    }
}

/// A single line of `light` and `shade` inside a border of [`LINE`].
fn edge(light: Rgba, shade: Rgba) -> [BoxShadow; 2] {
    [upper_left(light, 2.0 * LINE), lower_right(shade, 2.0 * LINE)]
}

/// A hard copy of the box beside it, `x` to the right and `y` below.
fn copy(color: Rgba, x: f32, y: f32) -> BoxShadow {
    BoxShadow::new(px(x), px(y), color.into())
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct MacOs8 {
    /// An inactive window is a flat light gray without stripes and boxes.
    window_active: bool,
}

impl MacOs8 {
    pub fn new(window_active: bool) -> MacOs8 {
        MacOs8 { window_active }
    }

    /// `colors` drawn in this look.
    pub fn palette(self, colors: &'static Palette) -> &'static Palette {
        MADE.with(|made| {
            made.palette(self, colors, |colors| {
                let face = Gray::Face.of(colors);
                Palette {
                    window: if self.window_active { Gray::Frame.of(colors) } else { face },
                    layer: face,
                    popup: face,
                    divider: Gray::Rule.of(colors),
                    // Gray says that something cannot be used now, so quiet text is only a little lighter.
                    text_secondary: mix(colors.text, face, if self.window_active { 0.06 } else { QUIET_BEHIND }),
                    ..*colors
                }
            })
        })
    }

    /// The line around the window and its content: gray while another window is in front.
    fn outline(self, p: &Palette) -> Rgba {
        if self.window_active { Gray::Outline.of(p) } else { p.brightness.dark_or(Gray::Outline, Gray::Pressed).of(p) }
    }

    /// The text of a title bar.
    fn title_ink(self, p: &Palette) -> Rgba {
        if self.window_active { p.text } else { p.text_tertiary.legible_on(p.window, QUIET_CONTRAST - 1.0) }
    }

    /// A box in a title bar: sunk into it, with a plate lit from the lower right.
    fn caption(self, p: &Palette, state: State) -> Surface {
        if !self.window_active {
            return Surface::filled(CLEAR).marked(CLEAR).rounded(0.0);
        }
        let [from, to] = match state {
            State::Pressed => [Gray::Pressed, Gray::Shade],
            State::Rest | State::Hovered | State::Chosen | State::ChosenHovered | State::Focused | State::Disabled => {
                [Gray::Shade, Gray::Light]
            }
        };
        let outline = p.brightness.dark_or(hex(0x0A0A0A), hex(0x222222));
        let plate = gpui::linear_gradient(
            135.0,
            gpui::linear_color_stop(from.of(p), 0.0),
            gpui::linear_color_stop(to.of(p), 1.0),
        );
        Surface::filled(plate).marked(p.brightness.dark_or(Gray::Light.of(p), outline)).rounded(0.0).shaded([
            ring(outline, 2.0 * LINE),
            upper_left(Gray::Rule.of(p), LINE),
            lower_right(Gray::Light.of(p), LINE),
        ])
    }

    /// A push button.
    fn button(p: &Palette, state: State) -> Surface {
        let cut =
            |face: Gray, cut: Cut| Surface::filled(face.of(p)).bordered(Gray::Outline.of(p)).shaded(cut.lines(LINE, p));
        match state {
            State::Pressed => {
                let hollow = Cut { upper_left: [Gray::Outline, Gray::Pressed], lower_right: [Gray::Rule, Gray::Deep] };
                cut(Gray::Pressed, hollow).inked(WHITE).marked(WHITE)
            }
            State::Disabled => {
                Surface::filled(Gray::Face.of(p)).bordered(Gray::Rule.of(p)).inked(p.disabled_on(p.layer))
            }
            State::Rest | State::Hovered | State::Chosen | State::ChosenHovered | State::Focused => {
                let raised = Cut { upper_left: [Gray::Face, Gray::Light], lower_right: [Gray::Deep, Gray::Dim] };
                cut(Gray::Face, raised).inked(p.text)
            }
        }
        .rounded(BUTTON_RADIUS)
    }

    /// A square plate of the bars, or, switched on, the hollow it leaves.
    fn plate(self, p: &Palette, state: State) -> Surface {
        // The tools of a window that is not in front are out of reach.
        let state = if self.window_active { state } else { State::Disabled };
        let cut = |face: Gray, cut: Cut| Surface::filled(face.of(p)).shaded(cut.lines(0.0, p));
        match state {
            State::Rest | State::Hovered | State::Focused => {
                cut(Gray::Face, Cut { upper_left: [Gray::Shade, Gray::Light], lower_right: [Gray::Pressed, Gray::Dim] })
            }
            State::Pressed | State::Chosen | State::ChosenHovered => {
                let hollow = Cut { upper_left: [Gray::Outline, Gray::Pressed], lower_right: [Gray::Deep, Gray::Dim] };
                cut(Gray::Shade, hollow).inked(p.brightness.dark_or(p.text, BLACK))
            }
            State::Disabled => Surface::filled(Gray::Pane.of(p))
                .shaded([ring(Gray::Dim.of(p), LINE)])
                .inked(p.disabled_on(Gray::Pane.of(p))),
        }
        .rounded(0.0)
    }

    /// A field: white paper sunk into the gray around it.
    fn field(p: &Palette, state: State) -> Surface {
        let field = Surface::filled(p.content).bordered(Gray::Outline.of(p)).rounded(0.0);
        match state {
            State::Focused => field.shaded([around(tint(p, step::FOCUS), 2.0 * LINE)]),
            State::Rest | State::Hovered | State::Pressed | State::Chosen | State::ChosenHovered | State::Disabled => {
                field.shaded([copy(Gray::Light.of(p), LINE, LINE), copy(Gray::Dim.of(p), -LINE, -LINE)])
            }
        }
    }

    /// The box of a check box and, round, of a radio button.
    fn check(p: &Palette) -> Surface {
        Surface::filled(Gray::Face.of(p))
            .bordered(Gray::Outline.of(p))
            .marked(p.text)
            .shaded(edge(Gray::Light.of(p), Gray::Shade.of(p)))
    }

    /// What is selected; `idle`: something else has the keyboard.
    fn selected(p: &Palette, idle: bool) -> Rgba {
        if idle {
            return Gray::Frame.of(p);
        }
        let [day, night] = step::SELECTED;
        accent(p, settled(p, p.brightness.dark_or(night, day)))
    }

    /// The colored plate of what can be moved.
    fn handle(p: &Palette) -> Surface {
        Surface::filled(tint(p, step::FACE))
            .bordered(Gray::Outline.of(p))
            .beveled(tint(p, step::LIGHT), tint(p, step::GRIP))
            .rounded(0.0)
    }

    /// The dark bar of a menu.
    fn menu_bar(p: &Palette) -> Surface {
        Surface::filled(tint(p, step::MENU)).inked(WHITE).rounded(0.0)
    }

    /// A groove: a dark line with a light one beside it.
    fn groove(p: &Palette, light: BoxShadow) -> Surface {
        Surface::filled(Gray::Rule.of(p)).beveled(Gray::Light.of(p), Gray::Rule.of(p)).shaded([light])
    }
}

impl Look for MacOs8 {
    fn surface(&self, part: Part, state: State, p: &Palette) -> Surface {
        let chosen = matches!(state, State::Chosen | State::ChosenHovered);
        let outline = Gray::Outline.of(p);
        let light = Gray::Light.of(p);
        let pane = Gray::Pane.of(p);
        match part {
            Part::TabStrip => Surface::filled(p.window).bordered(self.outline(p)),
            Part::WindowEdge => Surface::filled(CLEAR).bordered(self.outline(p)).shaded(edge(light, Gray::Shade.of(p))),
            // The content is cut into the frame: a black line, and beside it the frame's shade and light.
            Part::WindowBody => {
                let (line, shade) = (self.outline(p), Gray::Shade.of(p));
                Surface::filled(pane).shaded([
                    copy(shade, -2.0 * LINE, 0.0),
                    copy(light, 2.0 * LINE, 2.0 * LINE),
                    copy(light, 0.0, 2.0 * LINE),
                    copy(line, -LINE, 0.0),
                    copy(line, LINE, LINE),
                    copy(line, -LINE, LINE),
                    copy(line, LINE, 0.0),
                ])
            }
            Part::CaptionMinimize
            | Part::CaptionMaximize
            | Part::CaptionClose
            | Part::DialogClose
            | Part::DialogMaximize => self.caption(p, state),
            Part::DialogTitle => {
                Surface::filled(p.window).bordered(self.outline(p)).inked(self.title_ink(p)).rounded(0.0).shaded([
                    BoxShadow::new(px(-2.0 * LINE), px(0.0), Gray::Shade.of(p).into()).inset(),
                    BoxShadow::new(px(2.0 * LINE), px(2.0 * LINE), light.into()).inset(),
                ])
            }
            Part::Frame => Surface::filled(pane),
            Part::Bar => Surface::filled(CLEAR).bordered(CLEAR),
            Part::CommandBar => Surface::filled(CLEAR).shaded([
                BoxShadow::new(px(0.0), px(2.0 * LINE), light.into()).inset(),
                BoxShadow::new(px(0.0), px(LINE), Gray::Dim.of(p).into()).inset(),
            ]),
            Part::MenuTitle => match state {
                State::Pressed | State::Chosen | State::ChosenHovered => Self::menu_bar(p),
                State::Rest | State::Hovered | State::Focused | State::Disabled => {
                    Surface::filled(CLEAR).inked(self.title_ink(p)).rounded(0.0)
                }
            },
            Part::StatusBar => Surface::filled(pane).bordered(self.outline(p)).shaded([BoxShadow::new(
                px(0.0),
                px(2.0 * LINE),
                light.into(),
            )
            .inset()]),
            Part::Sidebar => {
                Surface::filled(Gray::Sheet.of(p)).bordered(self.outline(p)).shaded([copy(self.outline(p), 0.0, -LINE)])
            }
            Part::Files | Part::SideColumn => {
                Surface::filled(p.content).bordered(self.outline(p)).shaded([copy(self.outline(p), 0.0, -LINE)])
            }
            Part::Reflection => Surface::filled(CLEAR),
            Part::Shelf => Surface::filled(pane),
            Part::Tab if chosen => {
                Surface::filled(pane).bordered(self.outline(p)).beveled(light, Gray::Shade.of(p)).inked(p.text)
            }
            Part::Tab => {
                let line = if state == State::Focused { tint(p, step::FOCUS) } else { self.outline(p) };
                let face = if self.window_active { Gray::Dim } else { Gray::Frame };
                Surface::filled(face.of(p)).bordered(line).beveled(Gray::Frame.of(p), Gray::Rule.of(p)).inked(p.text)
            }
            Part::StripButton => match state {
                State::Pressed => self.plate(p, state),
                State::Rest
                | State::Hovered
                | State::Chosen
                | State::ChosenHovered
                | State::Focused
                | State::Disabled => Surface::filled(CLEAR).inked(self.title_ink(p)).rounded(0.0),
            },
            Part::TabPair => Surface::filled(CLEAR).bordered(CLEAR),
            Part::HalfHead if chosen => Surface::filled(pane).bordered(self.outline(p)).inked(p.text),
            Part::HalfHead => Surface::filled(Gray::Frame.of(p)).bordered(self.outline(p)).inked(mix(
                p.text,
                Gray::Frame.of(p),
                QUIET_BEHIND,
            )),
            Part::ToolRow => Surface::filled(CLEAR),
            Part::ToolDivider => Self::groove(p, copy(light, LINE, 0.0)),
            Part::ToolButton(_) | Part::IconButton | Part::Chip => self.plate(p, state).bordered(CLEAR),
            Part::BarField | Part::Field => Self::field(p, state),
            Part::FieldButton => match state {
                State::Pressed => Surface::filled(Self::selected(p, false)),
                State::Rest
                | State::Hovered
                | State::Chosen
                | State::ChosenHovered
                | State::Focused
                | State::Disabled => Surface::filled(CLEAR),
            }
            .rounded(0.0),
            Part::Strip => Surface::filled(Gray::Frame.of(p)).bordered(outline),
            Part::Pill => self.plate(p, state),
            Part::MenuEntry => Self::menu_bar(p),
            Part::MenuButton => match state {
                State::Hovered | State::Pressed | State::ChosenHovered => Self::menu_bar(p),
                State::Rest | State::Chosen | State::Focused | State::Disabled => self.plate(p, State::Rest),
            },
            Part::Button | Part::DropDown | Part::ActionButton => Self::button(p, state),
            // The end of a pop-up button, with a groove of its own.
            Part::DropDownEnd => Surface::filled(CLEAR).inked(p.text).shaded([
                BoxShadow::new(px(2.0 * LINE), px(0.0), light.into()).inset(),
                BoxShadow::new(px(LINE), px(0.0), Gray::Dim.of(p).into()).inset(),
            ]),
            Part::PrimaryButton => {
                let button = Self::button(p, state);
                let dim = state == State::Disabled;
                button.shaded([
                    around(if dim { Gray::Rule.of(p) } else { outline }, DEFAULT_RING),
                    around(Gray::Deep.of(p), DEFAULT_RING - LINE),
                    copy(Gray::Face.of(p), -LINE, -LINE).spread_radius(px(DEFAULT_RING - 2.0 * LINE)),
                    around(Gray::Dim.of(p), DEFAULT_RING - 2.0 * LINE),
                ])
            }
            Part::CheckMark | Part::Switch | Part::SwitchKnob => Self::check(p).rounded(0.0),
            Part::RadioRing if chosen => {
                let (from, to) = p.brightness.dark_or((Gray::Outline, Gray::Rule), (Gray::Pressed, Gray::Face));
                Surface::filled(slope(from.of(p), to.of(p)))
                    .bordered(outline)
                    .marked(p.brightness.dark_or(WHITE, BLACK))
            }
            Part::RadioRing => Surface::filled(slope(light, Gray::Dim.of(p))).bordered(outline).marked(p.text),
            Part::Knob => Self::handle(p),
            Part::Groove => {
                Surface::filled(Gray::Rule.of(p)).rounded(2.0).shaded([copy(light, LINE, LINE), ring(outline, LINE)])
            }
            Part::GrooveFilled => Surface::filled(CLEAR),
            Part::ProgressTrack => Surface::filled(slope(Gray::Rule.of(p), Gray::Face.of(p)))
                .rounded(0.0)
                .shaded([copy(light, LINE, LINE), ring(outline, LINE)]),
            Part::ProgressDone => Surface::filled(slope(tint(p, step::LIGHT), tint(p, step::SHADE)))
                .rounded(0.0)
                .shaded([ring(outline, LINE)]),
            Part::Group => Surface::filled(p.layer)
                .bordered(Gray::Rule.of(p))
                .rounded(0.0)
                .shaded([copy(light, LINE, LINE), upper_left(light, 2.0 * LINE)]),
            Part::SideEntry | Part::PageEntry => match state {
                State::Chosen | State::ChosenHovered => Surface::filled(Self::selected(p, false)),
                State::Pressed => Surface::filled(Self::selected(p, true)),
                State::Rest | State::Hovered | State::Focused | State::Disabled => Surface::filled(CLEAR),
            }
            .inked(p.text)
            .marked(CLEAR)
            .rounded(0.0),
            Part::PageList => Surface::filled(Gray::Sheet.of(p)).bordered(outline).shaded([
                copy(light, 2.0 * LINE, 0.0),
                copy(outline, LINE, 0.0),
                BoxShadow::new(px(-LINE), px(0.0), Gray::Dim.of(p).into()).inset(),
            ]),
            Part::Popup | Part::Tooltip => Surface::filled(p.popup).bordered(outline).rounded(0.0).shaded([
                copy(Gray::Shadow.of(p), LINE, LINE),
                upper_left(light, 2.0 * LINE),
                lower_right(Gray::Shade.of(p), 2.0 * LINE),
            ]),
            // A window of its own: the frame lies around it and takes no room.
            Part::Dialog => {
                let frame = |color: Rgba, width: f32| around(color, width);
                Surface::filled(p.layer).bordered(outline).rounded(0.0).shaded([
                    copy(Gray::Shadow.of(p), LINE, LINE).spread_radius(px(FRAME)),
                    frame(outline, FRAME),
                    frame(Gray::Shade.of(p), FRAME - LINE),
                    copy(light, -LINE, -LINE).spread_radius(px(FRAME - 2.0 * LINE)),
                    frame(Gray::Frame.of(p), FRAME - 2.0 * LINE),
                    frame(Gray::Shade.of(p), LINE),
                    upper_left(light, 2.0 * LINE),
                ])
            }
            // No frame but a red edge: only an answer closes it.
            Part::Alert => Surface::filled(p.layer).bordered(Red::Deep.of(p)).rounded(0.0).shaded([
                copy(Gray::Shadow.of(p), LINE, LINE).spread_radius(px(ALERT_FRAME)),
                around(outline, ALERT_FRAME),
                copy(Red::Edge.of(p), -LINE, 0.0),
                around(Red::Deep.of(p), LINE),
                upper_left(light, 2.0 * LINE),
                lower_right(Gray::Shade.of(p), 2.0 * LINE),
            ]),
            Part::AlertTitle => Surface::filled(Red::Face.of(p)).bordered(outline).inked(p.text).rounded(0.0).shaded([
                BoxShadow::new(px(-2.0 * LINE), px(-2.0 * LINE), Red::Edge.of(p).into()).inset(),
                upper_left(Red::Light.of(p), 2.0 * LINE),
                BoxShadow::new(px(0.0), px(-LINE), outline.into()).inset(),
            ]),
            Part::ColumnHead => match state {
                State::Chosen | State::ChosenHovered if !self.window_active => Surface::filled(Gray::Frame.of(p))
                    .shaded([upper_left(Gray::Dim.of(p), LINE), lower_right(light, LINE)]),
                State::Chosen | State::ChosenHovered | State::Pressed => Surface::filled(Gray::Shade.of(p))
                    .shaded([upper_left(Gray::Pressed.of(p), LINE), lower_right(Gray::Dim.of(p), LINE)]),
                State::Rest | State::Hovered | State::Focused | State::Disabled => Surface::filled(Gray::Face.of(p))
                    .shaded([upper_left(light, LINE), lower_right(Gray::Shade.of(p), LINE)]),
            }
            .bordered(Gray::Pressed.of(p))
            .inked(p.text)
            .rounded(0.0),
            Part::Separator => Self::groove(p, copy(light, 0.0, LINE)),
            // Another window is in front: an empty channel.
            Part::ScrollTrack => match state {
                _ if !self.window_active => Surface::filled(Gray::Sheet.of(p)),
                State::Disabled => Surface::filled(Gray::Sheet.of(p)),
                State::Rest
                | State::Hovered
                | State::Pressed
                | State::Chosen
                | State::ChosenHovered
                | State::Focused => Surface::filled(Gray::Dim.of(p)).shaded([
                    upper_left(Gray::Rule.of(p), 3.0 * LINE),
                    lower_right(Gray::Frame.of(p), 2.0 * LINE),
                    upper_left(Gray::Deep.of(p), 2.0 * LINE),
                ]),
            }
            .bordered(self.outline(p))
            .rounded(0.0),
            Part::ScrollArrow => match state {
                _ if !self.window_active => return Surface::filled(CLEAR).bordered(CLEAR).inked(CLEAR),
                State::Disabled => Surface::filled(Gray::Sheet.of(p)).inked(Gray::Shade.of(p)),
                State::Pressed => {
                    Surface::filled(Gray::Shade.of(p)).inked(p.text).shaded(edge(Gray::Pressed.of(p), Gray::Dim.of(p)))
                }
                State::Rest | State::Hovered | State::Chosen | State::ChosenHovered | State::Focused => {
                    Surface::filled(Gray::Face.of(p)).inked(p.text).shaded(edge(light, Gray::Dim.of(p)))
                }
            }
            .bordered(self.outline(p))
            .rounded(0.0),
            Part::ScrollBox if !self.window_active => Surface::filled(CLEAR).bordered(CLEAR),
            Part::ScrollBox => Self::handle(p).shaded(edge(tint(p, step::LIGHT), tint(p, step::SHADE))),
        }
    }

    fn item(&self, form: ItemForm, standing: ItemStanding, p: &Palette) -> ItemSkin {
        let plain = ItemSkin {
            ground: None,
            under: p.content,
            ink: p.text,
            quiet_ink: p.text_secondary,
            plate: None,
            focus_line: Some(tint(p, step::FOCUS)),
        };
        if !standing.chosen {
            return plain;
        }
        match form {
            ItemForm::Row => {
                let under = Self::selected(p, standing.idle);
                ItemSkin {
                    ground: Some(Surface::filled(under).rounded(0.0)),
                    under,
                    quiet_ink: p.text_secondary.legible_on(under, QUIET_CONTRAST),
                    ..plain
                }
            }
            // Of an icon only the name is marked.
            ItemForm::Cell => {
                let plate = if standing.idle { Gray::Pressed.of(p) } else { tint(p, step::MENU) };
                ItemSkin { ink: WHITE, quiet_ink: WHITE, plate: Some(plate), ..plain }
            }
        }
    }

    fn stage(&self, _: &Palette) -> Option<Stage> {
        None
    }

    fn pane_ground(&self, p: &Palette) -> Rgba {
        p.content
    }

    fn focus_line(&self, p: &Palette) -> Rgba {
        tint(p, step::FOCUS)
    }

    fn drop_mark(&self) -> DropMark {
        DropMark::Triangles
    }

    fn sort_mark(&self) -> SortMark {
        SortMark::AtEdge
    }

    fn sizes(&self) -> Sizes {
        Sizes {
            radii: Radii { control: 0.0, overlay: 0.0, tab: 0.0, panel: 0.0, pill: 0.0 },
            title_bar: TitleBarForm::Headed { head: TITLE_BAR, tabs: 32.0 },
            window_frame: FRAME,
            buttons: WindowButtons::Own {
                caption: Caption {
                    button: v2(CAPTION, CAPTION),
                    close: v2(CAPTION, CAPTION),
                    place: CaptionPlace::CloseFirst,
                    marks: CaptionMarks::Boxes,
                    mark: 12.0,
                    gap: 5.0,
                    drop: 0.0,
                    end: 0.0,
                },
                corner: OwnCorner {
                    close: v2(CAPTION, CAPTION),
                    place: CaptionPlace::CloseFirst,
                    inset: v2(1.0, 5.0 - TITLE_BAR),
                },
            },
            dialog: DialogForm {
                title_bar: TITLE_BAR,
                frame: FRAME,
                title: TitlePlace::Middle,
                behind: Behind::Inactive,
                alert: Some(AlertForm { frame: ALERT_FRAME, sign: Some(AlertSign { side: 32.0, gap: 20.0 }) }),
                buttons: ButtonRow { gap: 12.0, order: ButtonOrder::ActionLast },
            },
            slider: SliderForm { knob: v2(17.0, 18.0), shape: KnobShape::Pointer, groove: 5.0 },
            scroll: ScrollForm::Channel { breadth: 16.0, arrow: 16.0 },
            progress: ProgressForm { height: 12.0, radius: 0.0 },
            tab: TabForm::Rider { slant: 8.0, head: 2.0 },
            titles: Titles {
                weight: FontWeight::BOLD,
                growth: 0.0,
                front_tab: FontWeight::NORMAL,
                default_button: FontWeight::NORMAL,
                line: Titles::LINE,
                below: 6.0,
            },
            pair_plate: PairPlate { head: 0.0, end: 0.0, foot: LINE },
            check: 14.0,
            tick: TickForm { scale: 1.2, line: 2.0 },
            radio_dot: 6.0,
            place_mark: PlaceMark { width: 0.0, side_height: 0.0, page_height: 0.0, radius: 0.0 },
            rows: RowForm { list_inset: 0.0, side_margin: V2::ZERO, merged: false },
            menu: MenuForm { row_margin: 0.0, divider_margin: 0.0, framed: true },
            group: GroupForm {
                border: LINE,
                inset: m::SETTINGS_SPACE_L,
                ruled: false,
                head_size: m::FONT_BODY,
                head_weight: FontWeight::BOLD,
                below_title: m::SETTINGS_SPACE_S,
                head: HeadPlace::InLine,
            },
            page_list: PageListForm::Pane,
            switch: SwitchForm::CheckBox,
            arrows: ArrowForm::Solid,
            in_effect: EffectMark::Form,
            item_line: 0.0,
            focused_foot: LINE,
            tool_button: 24.0,
            tool_rim: 0.0,
            tool_gap: 0.0,
            nav_gap: 6.0,
            bar_field: 24.0,
            push_button: 22.0,
            strip_button: 18.0,
            small_button: 22.0,
            field: 24.0,
            field_line: Some(18.0),
            head_boxes: true,
            head_inset: V2::ZERO,
            head_line_inset: 0.0,
            list_head: Some(Rounding::All(0.0)),
            below_tab: 0.0,
            pane_gap: 0.0,
        }
    }

    fn pinstripes(&self, title: Part, p: &Palette) -> Option<Pinstripes> {
        let (light, shade) = match title {
            Part::AlertTitle => (Red::Light.of(p), Red::Deep.of(p)),
            _ => (Gray::Light.of(p), Gray::Deep.of(p)),
        };
        self.window_active.then_some(Pinstripes { light, shade, pairs: 6 })
    }

    fn list_sheet(&self, p: &Palette) -> Option<ListSheet> {
        Some(ListSheet { ground: Gray::Sheet.of(p), sorted: Gray::Sorted.of(p), line: Gray::RowLine.of(p) })
    }

    fn shows_activity(&self) -> bool {
        true
    }
}
