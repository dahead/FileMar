//! How the interface is drawn: a control names the [`Part`] it is and the [`State`] it is in, and the palette's
//! [`Look`] gives it the [`Surface`] to wear ([`Dress`]). The looks are [`Flat`] (plain surfaces), [`Aqua`]
//! (metal and glass in front of a [`Stage`] of real depth), [`Windows8`] (square, in a colored window frame),
//! [`Windows10`] (flat blocks below a title bar in the accent color), [`MacOs8`] (gray plates in hard light below a
//! title bar with pinstripes) and [`Tahoe`] (panels and capsules of glass floating on one ground); no control knows
//! which one is on.

mod aqua;
mod flat;
mod forms;
mod macos8;
mod made;
mod shade;
mod surface;
mod tahoe;
mod tint;
mod windows10;
mod windows8;

pub use aqua::Aqua;
pub use flat::Flat;
pub use forms::{
    ArrowForm, Bevel, CaptionMarks, CaptionPlace, EffectMark, HeadPlace, KnobShape, ListSheet, Pinstripes,
    ProgressForm, ScrollForm, ScrollThumb, SliderForm, SwitchForm, TabForm, TitleBarForm,
};
pub use macos8::MacOs8;
pub use surface::{Dress, DressControl, Rounding, Surface};
pub use tahoe::Tahoe;
pub use windows8::Windows8;
pub use windows10::Windows10;

use super::{Palette, metrics as m};
use crate::geom::V2;
use gpui::{FontWeight, Rgba, Sky};

/// What a piece of the interface is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The title bar with the tabs.
    TabStrip,
    /// The line around the window.
    WindowEdge,
    /// What lies below the title bar, all together, inside the window's frame.
    WindowBody,
    /// The button that folds the window away.
    CaptionMinimize,
    /// The button that makes the window as large as the screen, or gives it its own size back.
    CaptionMaximize,
    /// The button that closes the window.
    CaptionClose,
    /// What the bars below the title bar lie on, all together.
    Frame,
    /// One bar of the frame.
    Bar,
    /// The bar of the commands.
    CommandBar,
    /// A menu's title in the menu bar.
    MenuTitle,
    StatusBar,
    /// The navigation pane.
    Sidebar,
    /// The pane of the file list.
    Files,
    /// The pane of the preview and the shelf.
    SideColumn,
    /// What the floor mirrors of a pane, below it.
    Reflection,
    /// The shelf's area in the side column.
    Shelf,
    /// The front tab, or one under the pointer.
    Tab,
    /// What the halves of a split view lie on in the tab strip, together.
    TabPair,
    /// A round button of the tab strip.
    StripButton,
    /// What a row of joined buttons in the bars lies on.
    ToolRow,
    /// The line between two groups of buttons in the bars.
    ToolDivider,
    /// A button of the bars, at its place in the row.
    ToolButton(Seat),
    /// A text field or the address in the bars.
    BarField,
    /// A button inside such a field: a folder of the address, refresh.
    FieldButton,
    /// The strip of the shells' names above them.
    Strip,
    /// A shell's name in the strip.
    Pill,
    /// The entry of a popup menu under the pointer.
    MenuEntry,
    /// A word's button in a popup menu's row of choices.
    MenuButton,
    /// A filter chip.
    Chip,
    /// A push button in the content.
    Button,
    /// The dialog's default button.
    PrimaryButton,
    /// The button of a page's main action, which Enter does not click.
    ActionButton,
    /// A small framed button or toggle that shows only an icon.
    IconButton,
    /// A drop-down's closed box.
    DropDown,
    /// Its end with the arrow.
    DropDownEnd,
    /// The box of a check box.
    CheckMark,
    /// The ring of a radio button; its mark is the dot.
    RadioRing,
    /// The track of a switch.
    Switch,
    /// The knob of a switch.
    SwitchKnob,
    /// The knob of a slider.
    Knob,
    /// The groove a slider's knob runs in.
    Groove,
    /// The part of the groove up to the knob.
    GrooveFilled,
    /// The whole of a progress bar.
    ProgressTrack,
    /// Its done part.
    ProgressDone,
    /// A text field in the content.
    Field,
    /// A box around related rows.
    Group,
    /// An entry of the navigation pane.
    SideEntry,
    /// What the settings' page list lies on.
    PageList,
    /// A page in the settings' list.
    PageEntry,
    /// A drop-down list, menu or card over the window.
    Popup,
    /// The small note that names what the pointer rests on.
    Tooltip,
    /// A modal dialog.
    Dialog,
    /// A question the program cannot go on without, and its title bar.
    Alert,
    AlertTitle,
    /// The button in a dialog's corner that closes it.
    DialogClose,
    /// The line above a half of a split view that names its folder; chosen: the half has the keyboard.
    HalfHead,
    /// The title bar of a dialog, where dialogs have one.
    DialogTitle,
    /// The button that maximizes a dialog.
    DialogMaximize,
    /// The head of a column of the list.
    ColumnHead,
    /// The line between two parts of a dialog.
    Separator,
    /// What the thumb of a scroll bar with arrows runs in; disabled: nothing scrolls.
    ScrollTrack,
    /// The box with the arrow at an end of such a bar.
    ScrollArrow,
    /// Its thumb; its bevel draws the grip.
    ScrollBox,
}

/// Where a button sits in a row of joined buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seat {
    /// It is the whole row.
    Alone,
    First,
    Middle,
    Last,
}

impl Seat {
    /// The seat at `index` in a row of `count` buttons.
    pub fn of(index: usize, count: usize) -> Seat {
        match (index == 0, index + 1 >= count) {
            (true, true) => Seat::Alone,
            (true, false) => Seat::First,
            (false, false) => Seat::Middle,
            (false, true) => Seat::Last,
        }
    }

    /// Whether another button is joined to its left side.
    fn follows(self) -> bool {
        match self {
            Seat::Middle | Seat::Last => true,
            Seat::Alone | Seat::First => false,
        }
    }

    /// The corners of `radius` it has where the row ends.
    fn corners(self, radius: f32) -> Rounding {
        match self {
            Seat::Alone => Rounding::All(radius),
            Seat::First => Rounding::Left(radius),
            Seat::Middle => Rounding::All(0.0),
            Seat::Last => Rounding::Right(radius),
        }
    }
}

/// How a part is right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Rest,
    Hovered,
    Pressed,
    /// Switched on, in front, or selected.
    Chosen,
    /// [`State::Chosen`] with the pointer over it.
    ChosenHovered,
    /// It has the keyboard.
    Focused,
    Disabled,
}

impl State {
    /// A toggle's state without the pointer.
    pub fn toggle(on: bool, enabled: bool) -> State {
        match (enabled, on) {
            (false, _) => State::Disabled,
            (true, true) => State::Chosen,
            (true, false) => State::Rest,
        }
    }
}

/// The form of a list item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemForm {
    /// A line of the details, list and tiles views.
    Row,
    /// An icon with its name below.
    Cell,
}

/// Where a selected row stands among the selected rows right above and below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Run {
    /// Neither the row above nor the one below is selected.
    #[default]
    Alone,
    First,
    Middle,
    Last,
}

impl Run {
    /// The place of a selected row whose neighbor `above` and `below` is selected too.
    pub fn of(above: bool, below: bool) -> Run {
        match (above, below) {
            (false, false) => Run::Alone,
            (false, true) => Run::First,
            (true, true) => Run::Middle,
            (true, false) => Run::Last,
        }
    }

    /// Whether the row above belongs to it.
    pub fn follows(self) -> bool {
        match self {
            Run::Middle | Run::Last => true,
            Run::Alone | Run::First => false,
        }
    }

    /// Whether the row below belongs to it.
    pub fn goes_on(self) -> bool {
        match self {
            Run::First | Run::Middle => true,
            Run::Alone | Run::Last => false,
        }
    }

    /// The corners of `radius` a row has where the run ends.
    fn corners(self, radius: f32) -> Rounding {
        match self {
            Run::Alone => Rounding::All(radius),
            Run::First => Rounding::Top(radius),
            Run::Middle => Rounding::All(0.0),
            Run::Last => Rounding::Bottom(radius),
        }
    }
}

/// How a list item is right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemStanding {
    /// Selected, or a drag would drop into it.
    pub chosen: bool,
    /// Under the pointer, or a drag is over it.
    pub touched: bool,
    pub pressed: bool,
    /// The list does not have the focus of the split view: its selection is gray.
    pub idle: bool,
    /// Its place among selected rows, where the view lays rows below each other.
    pub run: Run,
}

/// How a list item is drawn.
#[derive(Clone)]
pub struct ItemSkin {
    /// Behind the item; `None`: nothing.
    pub ground: Option<Surface>,
    /// The color under the item, for what fades into it.
    pub under: Rgba,
    /// The name.
    pub ink: Rgba,
    /// Everything else that is written.
    pub quiet_ink: Rgba,
    /// Behind the name alone (cells).
    pub plate: Option<Rgba>,
    /// The line around the item that has the keyboard; `None`: its ground says it already.
    pub focus_line: Option<Rgba>,
}

/// The room the panes stand in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub sky: Sky,
    /// The color between the sheets of light.
    pub deep: Rgba,
    /// The color of the light.
    pub lit: Rgba,
}

/// The arrow at the end of a drop-down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropMark {
    /// One chevron: the list opens below.
    Down,
    /// Two small triangles.
    UpAndDown,
    /// One small solid triangle.
    Triangle,
    /// Two small solid triangles of whole pixels.
    Triangles,
}

/// Where a column's head shows the sort order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortMark {
    /// Beside the label.
    AtLabel,
    /// At the head's right end.
    AtEdge,
    /// Above the label, at the head's upper edge.
    Above,
}

/// The corners of what wears no surface with corners of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radii {
    /// Buttons, text fields, highlights in lists.
    pub control: f32,
    /// Menus, tooltips, dialogs.
    pub overlay: f32,
    pub tab: f32,
    /// Plain grounds inside a card or pane.
    pub panel: f32,
    /// What is as round as its height allows: the chips of the tab groups.
    pub pill: f32,
}

/// The short bar at the left edge of an entry that says: this is the place shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaceMark {
    pub width: f32,
    /// Its height in the navigation pane.
    pub side_height: f32,
    /// Its height in the settings' page list.
    pub page_height: f32,
    pub radius: f32,
}

/// The window's own buttons in the title bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caption {
    /// Minimize and maximize.
    pub button: V2,
    pub close: V2,
    pub place: CaptionPlace,
    pub marks: CaptionMarks,
    /// Side of the box a button's symbol is drawn in.
    pub mark: f32,
    /// Space between two buttons.
    pub gap: f32,
    /// How far below the button's middle its glyph stands.
    pub drop: f32,
    /// Space between the last button and the window's edge.
    pub end: f32,
}

impl Caption {
    /// What `count` buttons side by side take of the title bar, with their distance from the window's edge.
    pub fn room(&self, count: usize) -> f32 {
        let count = count as f32;
        self.end + count * self.button.x + (count - 1.0).max(0.0) * self.gap
    }
}

/// The look's own buttons in a dialog's upper corner. The one that closes lies wholly in the dialog's padding, so it
/// never covers the content or a scroll bar at its edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnCorner {
    pub close: V2,
    pub place: CaptionPlace,
    /// Its distance from the dialog's side and upper edge; negative: outside, in the title bar.
    pub inset: V2,
}

/// Whose buttons a window and its dialogs show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowButtons {
    /// The system's: where it has them, drawn the way it draws them.
    System,
    /// The look's own.
    Own { caption: Caption, corner: OwnCorner },
}

/// How dialogs are framed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DialogForm {
    /// Height of the title bar above the dialog, 0 for none.
    pub title_bar: f32,
    /// Width of the frame that lies around the dialog and its title bar.
    pub frame: f32,
    pub title: TitlePlace,
    pub behind: Behind,
    /// How questions differ from the other dialogs; `None`: not at all.
    pub alert: Option<AlertForm>,
    pub buttons: ButtonRow,
}

/// What tells that a dialog keeps the window behind it out of reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behind {
    /// The window is dimmed.
    Dimmed,
    /// The window looks like one that is not in front.
    Inactive,
}

/// A question in a frame of its own, without a close button: only an answer closes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlertForm {
    /// Width of the frame around it and its title bar.
    pub frame: f32,
    /// The caution sign beside the question; `None`: the question stands alone.
    pub sign: Option<AlertSign>,
}

/// The caution sign beside a question.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlertSign {
    pub side: f32,
    /// Space between the sign and the question.
    pub gap: f32,
}

/// The buttons at the bottom of a dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonRow {
    pub gap: f32,
    pub order: ButtonOrder,
}

impl ButtonRow {
    pub const USUAL: ButtonRow = ButtonRow { gap: 8.0, order: ButtonOrder::ActionFirst };
}

/// Where the button that does what the dialog is for stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonOrder {
    ActionFirst,
    ActionLast,
}

/// Where a dialog's title bar writes the program's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlePlace {
    Middle,
    Start,
}

/// The letters of titles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Titles {
    /// Titles of dialogs and pages.
    pub weight: FontWeight,
    /// How much larger than usual they are.
    pub growth: f32,
    /// The front tab.
    pub front_tab: FontWeight,
    /// The label of a dialog's default button.
    pub default_button: FontWeight,
    /// Height of a dialog title's line, as a share of its letters'.
    pub line: f32,
    /// Space between a question and what stands below it.
    pub below: f32,
}

impl Titles {
    /// The height of a line where nothing else is said: the golden ratio.
    pub const LINE: f32 = std::f32::consts::GOLDEN_RATIO;
}

/// The mark in a checked box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TickForm {
    /// How much larger than usual it is.
    pub scale: f32,
    /// Width of its line.
    pub line: f32,
}

impl TickForm {
    pub const USUAL: TickForm = TickForm { scale: 1.0, line: 2.0 };
}

/// How far the ground of a highlighted entry stays off the entries above and below it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowForm {
    /// The rows of the lists: at the upper and at the lower end.
    pub list_inset: f32,
    /// The entries of the navigation pane: from the pane's edges, and above and below.
    pub side_margin: V2,
    /// Whether the grounds of selected rows below each other touch, as one piece.
    pub merged: bool,
}

impl RowForm {
    pub const INSET: RowForm = RowForm { list_inset: 1.0, side_margin: V2 { x: 4.0, y: 1.0 }, merged: false };
}

/// How far the parts of a popup menu stay off its border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuForm {
    /// The ground of the highlighted entry.
    pub row_margin: f32,
    /// The ends of a separator.
    pub divider_margin: f32,
    /// Whether menus wear the line and shadows of the other popups instead of a soft shadow of their own.
    pub framed: bool,
}

impl MenuForm {
    pub const INSET: MenuForm = MenuForm { row_margin: 4.0, divider_margin: 8.0, framed: false };
}

/// A box around related rows, with its heading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupForm {
    /// Width of the line around it.
    pub border: f32,
    /// Space between the box and its rows, at the left and right.
    pub inset: f32,
    /// Whether lines divide its rows.
    pub ruled: bool,
    /// The letters of its heading.
    pub head_size: f32,
    pub head_weight: FontWeight,
    /// Space between a page's title and its first heading.
    pub below_title: f32,
    pub head: HeadPlace,
}

impl GroupForm {
    /// A card.
    pub const CARD: GroupForm = GroupForm {
        border: 1.0,
        inset: m::SETTINGS_SPACE_L,
        ruled: true,
        head_size: m::FONT_BODY,
        head_weight: FontWeight::SEMIBOLD,
        below_title: m::SETTINGS_SPACE_M,
        head: HeadPlace::Above,
    };
}

/// How the settings' page list is told from the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageListForm {
    /// By a line between them.
    Divided,
    /// By a ground of its own that reaches to the dialog's edges.
    Pane,
    /// By a card of its own that keeps `inset` off the dialog's edges.
    Card { inset: f32 },
}

/// The plate under the two tabs of a split view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairPlate {
    /// Its distance from the upper edge of the tab strip.
    pub head: f32,
    /// Its distance from the end of its tabs.
    pub end: f32,
    /// Its distance from the lower edge of the tab strip.
    pub foot: f32,
}

/// Sizes that differ between the looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub radii: Radii,
    pub title_bar: TitleBarForm,
    /// The colored frame around what lies below the title bar, at the left, right and lower edge of a window that is
    /// not maximized.
    pub window_frame: f32,
    pub buttons: WindowButtons,
    pub dialog: DialogForm,
    pub slider: SliderForm,
    pub scroll: ScrollForm,
    pub progress: ProgressForm,
    pub tab: TabForm,
    pub titles: Titles,
    pub pair_plate: PairPlate,
    /// Side of a check box and of a radio button.
    pub check: f32,
    pub tick: TickForm,
    /// Diameter of the dot in a chosen radio button.
    pub radio_dot: f32,
    pub place_mark: PlaceMark,
    pub rows: RowForm,
    pub menu: MenuForm,
    pub group: GroupForm,
    pub page_list: PageListForm,
    pub switch: SwitchForm,
    pub arrows: ArrowForm,
    pub in_effect: EffectMark,
    /// Width of the line around a highlighted list item: a field over the item keeps clear of it.
    pub item_line: f32,
    /// The lower line of a text field that has the keyboard.
    pub focused_foot: f32,
    /// Height of the buttons in the bars, with the rim of their row.
    pub tool_button: f32,
    /// The rim of a row of buttons in the bars around them.
    pub tool_rim: f32,
    /// Space between the buttons of a row in the bars.
    pub tool_gap: f32,
    /// Space between the rows of buttons at the left end of the navigation bar.
    pub nav_gap: f32,
    /// Height of the text fields in the bars.
    pub bar_field: f32,
    /// Height of the push buttons and drop-downs in the content.
    pub push_button: f32,
    /// Side of the buttons in the row of tabs.
    pub strip_button: f32,
    /// Side of the small buttons beside the rows of a dialog.
    pub small_button: f32,
    /// Height of the text fields in the content.
    pub field: f32,
    /// Height of a line in them, and so of the caret; `None`: the text's usual one.
    pub field_line: Option<f32>,
    /// Whether every column's head is a box of its own, not only the one that is pressed, sorted or pointed at.
    pub head_boxes: bool,
    /// How much smaller than its column a column's head is drawn, at each side.
    pub head_inset: V2,
    /// How much shorter than the list head the line between two columns is, at each end.
    pub head_line_inset: f32,
    /// The corners of the whole list head.
    pub list_head: Option<Rounding>,
    /// Space between the front tab and the bars below it.
    pub below_tab: f32,
    /// Space around and between the panes; 0: they lie edge to edge.
    pub pane_gap: f32,
}

/// A way to draw the interface.
pub trait Look: Sync {
    fn surface(&self, part: Part, state: State, p: &Palette) -> Surface;

    /// The skin of a list item.
    fn item(&self, form: ItemForm, standing: ItemStanding, p: &Palette) -> ItemSkin;

    /// The room behind the panes; `None`: they stand on the window's ground.
    fn stage(&self, p: &Palette) -> Option<Stage>;

    /// What a pane's content paints below itself (transparent where the pane shows).
    fn pane_ground(&self, p: &Palette) -> Rgba;

    /// The ring around the control the keys act on.
    fn focus_line(&self, p: &Palette) -> Rgba;

    /// What a drop-down shows at its end.
    fn drop_mark(&self) -> DropMark;

    /// Where a column's head shows the sort order.
    fn sort_mark(&self) -> SortMark;

    fn sizes(&self) -> Sizes;

    /// The lines across the title bars; `None`: they are plain.
    fn pinstripes(&self, _title: Part, _: &Palette) -> Option<Pinstripes> {
        None
    }

    /// The ruled sheet of the details view; `None`: its rows lie on the content's ground.
    fn list_sheet(&self, _: &Palette) -> Option<ListSheet> {
        None
    }

    /// Whether an inactive window is drawn differently.
    fn shows_activity(&self) -> bool;
}

impl Palette {
    /// The skin of `part` in `state`.
    pub fn surface(&self, part: Part, state: State) -> Surface {
        self.look.surface(part, state, self)
    }

    /// The skin of a list item.
    pub fn item(&self, form: ItemForm, standing: ItemStanding) -> ItemSkin {
        self.look.item(form, standing, self)
    }

    /// The corners of buttons, text fields and highlights.
    pub fn control_radius(&self) -> f32 {
        self.look.sizes().radii.control
    }

    /// Height of the title bar with the tabs.
    pub fn title_bar_height(&self) -> f32 {
        self.look.sizes().title_bar.height()
    }

    /// The corners of menus, tooltips and dialogs.
    pub fn overlay_radius(&self) -> f32 {
        self.look.sizes().radii.overlay
    }

    pub fn tab_radius(&self) -> f32 {
        self.look.sizes().radii.tab
    }

    /// The room behind the panes, if the look has one.
    pub fn stage(&self) -> Option<Stage> {
        self.look.stage(self)
    }

    /// Space around and between the panes (0: they lie edge to edge).
    pub fn pane_gap(&self) -> f32 {
        self.look.sizes().pane_gap
    }

    /// What a pane's content paints below itself.
    pub fn pane_ground(&self) -> Rgba {
        self.look.pane_ground(self)
    }
}
