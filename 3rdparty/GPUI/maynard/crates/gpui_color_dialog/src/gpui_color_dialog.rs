//! A color dialog for GPUI applications, after the Windows color dialog: a page of standard colors (a hexagon of
//! colors and a row of grays) and a page for any color (a spectrum of hue and saturation, a lightness bar and fields
//! for hue, saturation, lightness, red, green, blue and the hex code), OK and Cancel, "Select…" to pick a color from
//! the screen (only where the platform can, see [`gpui::App::pick_screen_color`]), and the new color above the
//! current one. The host shows the dialog's entity where it likes (usually centered over a dimmed window), gives it
//! the keyboard focus and listens for [`ColorDialogEvent`]. Colors, sizes and texts come from the host
//! ([`ColorDialogTheme`], [`ColorDialogTexts`]).

mod color;
mod honeycomb;

pub use color::{Channel, ColorState, Hsl, Rgb8};
pub use honeycomb::{Honeycomb, Swatch};

use gpui::{
    App, Background, Bounds, Context, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, PathBuilder, Pixels, Point, Render, Rgba,
    ScrollWheelEvent, SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas,
    div, fill, linear_color_stop, linear_gradient, point, prelude::FluentBuilder as _, px, quad,
    size,
};
use std::cell::Cell;
use std::rc::Rc;

/// What the dialog answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorDialogEvent {
    /// OK (or a double click on a standard color): the chosen color.
    Chosen(Rgb8),
    /// Cancel, Esc or the close button.
    Cancelled,
}

/// The dialog's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogTab {
    Standard,
    Custom,
}

/// The colors and sizes the dialog draws with.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorDialogTheme {
    /// The dialog's surface.
    pub surface: Rgba,
    /// The page under the tabs.
    pub panel: Rgba,
    /// The number and hex fields.
    pub field: Rgba,
    /// Buttons that are not the default one.
    pub button: Rgba,
    /// Any button or tab under the mouse.
    pub hover: Rgba,
    pub text: Rgba,
    /// Labels and the inactive tab.
    pub text_secondary: Rgba,
    pub border: Rgba,
    /// The default button, the focused field and the focus ring.
    pub accent: Rgba,
    /// Text on the accent.
    pub on_accent: Rgba,
    pub font_size: Pixels,
    pub title_size: Pixels,
    pub radius: Pixels,
}

impl Default for ColorDialogTheme {
    fn default() -> Self {
        let gray = |level: u32| gpui::rgb(level * 0x010101);
        Self {
            surface: gray(0x20),
            panel: gray(0x18),
            field: gray(0x10),
            button: gray(0x33),
            hover: gray(0x40),
            text: gray(0xF0),
            text_secondary: gray(0xA8),
            border: gray(0x48),
            accent: gpui::rgb(0x4C_A0_E0),
            on_accent: gray(0x00),
            font_size: px(13.0),
            title_size: px(14.0),
            radius: px(4.0),
        }
    }
}

/// The dialog's texts.
#[derive(Clone, Debug)]
pub struct ColorDialogTexts {
    pub title: SharedString,
    pub standard: SharedString,
    pub custom: SharedString,
    /// The label above the colors of either page.
    pub colors: SharedString,
    pub hue: SharedString,
    pub saturation: SharedString,
    pub lightness: SharedString,
    pub red: SharedString,
    pub green: SharedString,
    pub blue: SharedString,
    pub ok: SharedString,
    pub cancel: SharedString,
    /// The button that picks a color from the screen.
    pub pick: SharedString,
    /// Above the chosen color in the preview.
    pub new: SharedString,
    /// Below the color the dialog started with in the preview.
    pub current: SharedString,
}

impl ColorDialogTexts {
    fn channel(&self, channel: Channel) -> SharedString {
        match channel {
            Channel::Hue => self.hue.clone(),
            Channel::Saturation => self.saturation.clone(),
            Channel::Lightness => self.lightness.clone(),
            Channel::Red => self.red.clone(),
            Channel::Green => self.green.clone(),
            Channel::Blue => self.blue.clone(),
        }
    }
}

impl Default for ColorDialogTexts {
    fn default() -> Self {
        Self {
            title: "Colors".into(),
            standard: "Standard".into(),
            custom: "Custom".into(),
            colors: "Colors:".into(),
            hue: "Hue:".into(),
            saturation: "Sat:".into(),
            lightness: "Lum:".into(),
            red: "Red:".into(),
            green: "Green:".into(),
            blue: "Blue:".into(),
            ok: "OK".into(),
            cancel: "Cancel".into(),
            pick: "Select…".into(),
            new: "New".into(),
            current: "Current".into(),
        }
    }
}

/// A field one types into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Channel(Channel),
    Hex,
}

impl Field {
    /// The field's text for `state`.
    fn text(self, state: &ColorState) -> String {
        match self {
            Field::Channel(channel) => channel.get(state).to_string(),
            Field::Hex => state.rgb().to_hex(),
        }
    }

    fn max_len(self) -> usize {
        match self {
            Field::Channel(channel) => channel.digits(),
            Field::Hex => 6,
        }
    }

    fn accepts(self, character: char) -> bool {
        match self {
            Field::Channel(_) => character.is_ascii_digit(),
            Field::Hex => character.is_ascii_hexdigit(),
        }
    }

    /// Takes `text` into `state` once it says a color; a number past the field's end is held to it (and `text`
    /// with it).
    fn apply(self, text: &mut String, state: &mut ColorState) {
        match self {
            Field::Channel(channel) => {
                if let Ok(value) = text.parse::<u16>() {
                    channel.set(state, value);
                    if value > channel.max() {
                        *text = channel.max().to_string();
                    }
                }
            }
            Field::Hex => {
                if let Some(rgb) = Rgb8::parse_hex(text) {
                    state.set_rgb(rgb);
                }
            }
        }
    }

    fn id(self) -> SharedString {
        match self {
            Field::Channel(channel) => format!("color-field-{channel:?}").into(),
            Field::Hex => "color-field-hex".into(),
        }
    }
}

/// What is typed into a field and not yet replaced by the color's own text.
struct Draft {
    field: Field,
    text: String,
    /// The text is the field's own: the next key replaces it.
    fresh: bool,
}

/// The focus handles of the fields.
struct FieldFocus {
    channels: [FocusHandle; 6],
    hex: FocusHandle,
}

impl FieldFocus {
    fn of(&self, field: Field) -> &FocusHandle {
        match field {
            Field::Channel(channel) => match channel {
                Channel::Hue => &self.channels[0],
                Channel::Saturation => &self.channels[1],
                Channel::Lightness => &self.channels[2],
                Channel::Red => &self.channels[3],
                Channel::Green => &self.channels[4],
                Channel::Blue => &self.channels[5],
            },
            Field::Hex => &self.hex,
        }
    }
}

/// The dialog's buttons, tabs included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Tab(DialogTab),
    Ok,
    Cancel,
    /// Pick a color from the screen.
    Pick,
}

struct ButtonFocus {
    standard: FocusHandle,
    custom: FocusHandle,
    ok: FocusHandle,
    cancel: FocusHandle,
    pick: FocusHandle,
}

impl ButtonFocus {
    fn of(&self, button: Button) -> &FocusHandle {
        match button {
            Button::Tab(DialogTab::Standard) => &self.standard,
            Button::Tab(DialogTab::Custom) => &self.custom,
            Button::Ok => &self.ok,
            Button::Cancel => &self.cancel,
            Button::Pick => &self.pick,
        }
    }

    fn any_focused(&self, window: &Window) -> bool {
        [
            &self.standard,
            &self.custom,
            &self.ok,
            &self.cancel,
            &self.pick,
        ]
        .into_iter()
        .any(|handle| handle.is_focused(window))
    }
}

/// What the mouse is dragging on the custom page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    Spectrum,
    Lightness,
}

const PAGE_WIDTH: f32 = 276.0;
const PAGE_HEIGHT: f32 = 340.0;
const SPECTRUM_WIDTH: f32 = 214.0;
const SPECTRUM_HEIGHT: f32 = 176.0;
const BAR_WIDTH: f32 = 14.0;
const SIDE_WIDTH: f32 = 104.0;
const FIELD_WIDTH: f32 = 54.0;
const FIELD_HEIGHT: f32 = 22.0;
const BUTTON_HEIGHT: f32 = 26.0;
/// Pixels of a touchpad's scrolling that make one step of a field.
const WHEEL_STEP: f32 = 24.0;

/// The hues at the edges of the spectrum's six parts.
const HUES: [u32; 7] = [
    0xFF0000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0xFF00FF, 0xFF0000,
];

pub struct ColorDialog {
    /// The color the dialog started with.
    current: Rgb8,
    state: ColorState,
    tab: DialogTab,
    theme: ColorDialogTheme,
    texts: ColorDialogTexts,
    honeycomb: Honeycomb,
    focus: FocusHandle,
    fields: FieldFocus,
    buttons: ButtonFocus,
    draft: Option<Draft>,
    drag: Option<Drag>,
    /// Scrolling of a touchpad not yet a whole step.
    wheel: f32,
    /// The platform can pick a color from the screen (asked when the dialog opens): "Select…" is shown.
    can_pick: bool,
    spectrum_bounds: Rc<Cell<Bounds<Pixels>>>,
    bar_bounds: Rc<Cell<Bounds<Pixels>>>,
    honeycomb_bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl EventEmitter<ColorDialogEvent> for ColorDialog {}

impl Focusable for ColorDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ColorDialog {
    /// A dialog starting at `current`: on the standard page when that is a standard color, else on the custom page.
    pub fn new(
        current: Rgb8,
        theme: ColorDialogTheme,
        texts: ColorDialogTexts,
        cx: &mut Context<Self>,
    ) -> Self {
        let honeycomb = Honeycomb::new();
        let tab = if honeycomb.cell_of(current).is_some() {
            DialogTab::Standard
        } else {
            DialogTab::Custom
        };
        let stop = || cx.focus_handle().tab_stop(true);
        let buttons = ButtonFocus {
            standard: stop(),
            custom: stop(),
            ok: stop(),
            cancel: stop(),
            pick: stop(),
        };
        let can_pick = cx.can_pick_screen_color();
        cx.spawn(async move |this, cx| {
            if can_pick.await.unwrap_or(false) {
                this.update(cx, |this, cx| {
                    this.can_pick = true;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        let fields = FieldFocus {
            channels: std::array::from_fn(|_| stop()),
            hex: stop(),
        };
        Self {
            current,
            state: ColorState::new(current),
            tab,
            theme,
            texts,
            honeycomb,
            focus: cx.focus_handle(),
            fields,
            buttons,
            draft: None,
            drag: None,
            wheel: 0.0,
            can_pick: false,
            spectrum_bounds: Rc::default(),
            bar_bounds: Rc::default(),
            honeycomb_bounds: Rc::default(),
        }
    }

    /// The color chosen so far.
    pub fn color(&self) -> Rgb8 {
        self.state.rgb()
    }

    /// Takes `theme` (the host's theme may change while the dialog is open); redraws only when it differs.
    pub fn set_theme(&mut self, theme: ColorDialogTheme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            cx.notify();
        }
    }

    fn choose(&mut self, cx: &mut Context<Self>) {
        cx.emit(ColorDialogEvent::Chosen(self.state.rgb()));
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(ColorDialogEvent::Cancelled);
    }

    /// Lets the user pick a color from the screen; the picked color becomes the new one. When the
    /// platform fails to pick, "Select…" goes away.
    fn pick_from_screen(&mut self, cx: &mut Context<Self>) {
        let picked = cx.pick_screen_color();
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(color))) => this.take_picked(Rgb8::from_rgba(color), cx),
                Ok(Ok(None)) => {}
                Ok(Err(_)) | Err(_) => {
                    this.can_pick = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The color picked from the screen: on the standard page when it is one of its colors, else on the custom page.
    fn take_picked(&mut self, color: Rgb8, cx: &mut Context<Self>) {
        if self.honeycomb.cell_of(color).is_none() {
            self.tab = DialogTab::Custom;
        }
        self.change(|state| state.set_rgb(color), cx);
    }

    /// Changes the color from outside the fields: what was typed gives way to the new color.
    fn change(&mut self, change: impl FnOnce(&mut ColorState), cx: &mut Context<Self>) {
        change(&mut self.state);
        self.draft = None;
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" => {
                cx.stop_propagation();
                self.cancel(cx);
            }
            // A focused button takes Enter itself.
            "enter" if !self.buttons.any_focused(window) => {
                cx.stop_propagation();
                self.choose(cx);
            }
            "tab" => {
                cx.stop_propagation();
                self.cycle(modifiers.shift, window, cx);
            }
            _ => {}
        }
    }

    /// Moves the focus to the next (`backwards`: previous) field or button of the dialog, never out of it.
    fn cycle(&self, backwards: bool, window: &mut Window, cx: &mut App) {
        // GPUI's Tab order covers the whole window: walk on until the focus is inside the dialog again.
        for _ in 0..512 {
            if backwards {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            if self.focus.contains_focused(window, cx) && !self.focus.is_focused(window) {
                return;
            }
        }
    }

    /// The draft of `field`, started from the field's text when another field (or none) had one.
    fn draft_of(&mut self, field: Field) -> &mut Draft {
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.field != field)
        {
            self.draft = None;
        }
        let state = &self.state;
        self.draft.get_or_insert_with(|| Draft {
            field,
            text: field.text(state),
            fresh: true,
        })
    }

    fn field_key(&mut self, field: Field, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return;
        }
        let steps = match keystroke.key.as_str() {
            "up" => Some(1),
            "down" => Some(-1),
            "pageup" => Some(10),
            "pagedown" => Some(-10),
            _ => None,
        };
        if let Some(steps) = steps {
            if let Field::Channel(channel) = field {
                cx.stop_propagation();
                self.change(|state| channel.step(state, steps), cx);
            }
            return;
        }
        let typed = keystroke.key_char.as_deref().and_then(|text| {
            let mut characters = text.chars();
            characters
                .next()
                .filter(|character| characters.next().is_none() && field.accepts(*character))
        });
        let draft = self.draft_of(field);
        if keystroke.key == "backspace" {
            if draft.fresh {
                draft.text.clear();
            } else {
                draft.text.pop();
            }
        } else if let Some(character) = typed {
            if draft.fresh {
                draft.text.clear();
            }
            if draft.text.len() < field.max_len() {
                draft.text.push(character.to_ascii_uppercase());
            }
        } else {
            return;
        }
        draft.fresh = false;
        cx.stop_propagation();
        if let Some(draft) = &mut self.draft {
            field.apply(&mut draft.text, &mut self.state);
        }
        cx.notify();
    }

    fn field_wheel(&mut self, channel: Channel, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(WHEEL_STEP));
        self.wheel += f32::from(delta.y);
        let steps = (self.wheel / WHEEL_STEP).trunc();
        if steps != 0.0 {
            self.wheel -= steps * WHEEL_STEP;
            self.change(|state| channel.step(state, steps as i32), cx);
        }
        cx.stop_propagation();
    }

    fn start_drag(&mut self, drag: Drag, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.drag = Some(drag);
        self.drag_to(position, cx);
    }

    fn drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else { return };
        let fraction = |bounds: Bounds<Pixels>| {
            let x = (position.x - bounds.origin.x) / bounds.size.width;
            let y = (position.y - bounds.origin.y) / bounds.size.height;
            (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
        };
        let mut hsl = self.state.hsl();
        match drag {
            Drag::Spectrum => {
                let (x, y) = fraction(self.spectrum_bounds.get());
                hsl.hue = (x * 360.0).min(359.0);
                hsl.saturation = 1.0 - y;
                // Black and white show no hue: pick from the spectrum as it is drawn.
                if hsl.lightness <= 0.0 || hsl.lightness >= 1.0 {
                    hsl.lightness = 0.5;
                }
            }
            Drag::Lightness => hsl.lightness = 1.0 - fraction(self.bar_bounds.get()).1,
        }
        self.change(|state| state.set_hsl(hsl), cx);
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    fn honeycomb_click(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let origin = self.honeycomb_bounds.get().origin;
        let Some(color) = self
            .honeycomb
            .cell_at(event.position - origin)
            .map(|cell| cell.color)
        else {
            return;
        };
        self.change(|state| state.set_rgb(color), cx);
        if event.click_count == 2 {
            self.choose(cx);
        }
    }

    /// A text button; `primary` fills it with the accent.
    fn button(
        &self,
        button: Button,
        label: SharedString,
        primary: bool,
        window: &Window,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = &self.theme;
        let handle = self.buttons.of(button);
        let (background, text) = if primary {
            (theme.accent, theme.on_accent)
        } else {
            (theme.button, theme.text)
        };
        let hover = if primary {
            mix(theme.accent, theme.text, 0.15)
        } else {
            theme.hover
        };
        div()
            .id(SharedString::from(format!("color-button-{button:?}")))
            .track_focus(handle)
            .flex()
            .items_center()
            .justify_center()
            .h(px(BUTTON_HEIGHT))
            .w_full()
            .rounded(theme.radius)
            .bg(background)
            .text_color(text)
            .border_1()
            .border_color(if handle.is_focused(window) {
                theme.text
            } else {
                mix(background, theme.border, 0.6)
            })
            .hover(move |style| style.bg(hover))
            .child(label)
    }

    fn tab_header(
        &self,
        tab: DialogTab,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let active = self.tab == tab;
        let label = match tab {
            DialogTab::Standard => self.texts.standard.clone(),
            DialogTab::Custom => self.texts.custom.clone(),
        };
        let handle = self.buttons.of(Button::Tab(tab));
        let hover = theme.hover;
        div()
            .id(SharedString::from(format!("color-tab-{tab:?}")))
            .track_focus(handle)
            .px(px(12.0))
            .py(px(4.0))
            .mb(px(-1.0))
            .rounded_t(theme.radius)
            .border_1()
            .when(active, |header| {
                header
                    .bg(theme.panel)
                    .border_color(theme.border)
                    .border_b_0()
            })
            .when(!active, |header| {
                header
                    .border_color(gpui::transparent_black())
                    .text_color(theme.text_secondary)
                    .hover(move |style| style.bg(hover))
            })
            .when(handle.is_focused(window), |header| header.underline())
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tab = tab;
                this.drag = None;
                cx.notify();
            }))
    }

    fn standard_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cells: Vec<Swatch> = self.honeycomb.cells().to_vec();
        let selected = self.honeycomb.cell_of(self.state.rgb()).copied();
        let slot = self.honeycomb_bounds.clone();
        let drawing = canvas(
            move |bounds, _, _| slot.set(bounds),
            move |bounds, (), window, _| {
                for cell in &cells {
                    let moved = Swatch {
                        center: bounds.origin + cell.center,
                        ..*cell
                    };
                    let corners = moved.corners(cell.radius * 0.94);
                    paint_polygon(&corners, None, cell.color.to_rgba(), window);
                }
                if let Some(cell) = selected {
                    let moved = Swatch {
                        center: bounds.origin + cell.center,
                        ..cell
                    };
                    paint_polygon(
                        &moved.corners(cell.radius + px(1.0)),
                        Some(px(3.0)),
                        gpui::rgb(0x000000),
                        window,
                    );
                    paint_polygon(
                        &moved.corners(cell.radius + px(1.0)),
                        Some(px(1.25)),
                        gpui::rgb(0xFFFFFF),
                        window,
                    );
                }
            },
        )
        .size_full();
        let size = self.honeycomb.size();
        div()
            .id("color-honeycomb")
            .mx_auto()
            .mt(px(4.0))
            .w(size.width)
            .h(size.height)
            .child(drawing)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| this.honeycomb_click(event, cx)),
            )
    }

    fn custom_page(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hsl = self.state.hsl();
        let spectrum_slot = self.spectrum_bounds.clone();
        let spectrum = canvas(
            move |bounds, _, _| spectrum_slot.set(bounds),
            move |bounds, (), window, _| paint_spectrum(bounds, hsl, window),
        )
        .size_full();
        let bar_slot = self.bar_bounds.clone();
        let marker = self.theme.text;
        let bar = canvas(
            move |bounds, _, _| bar_slot.set(bounds),
            move |bounds, (), window, _| paint_lightness_bar(bounds, hsl, marker, window),
        )
        .size_full();
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("color-spectrum")
                            .w(px(SPECTRUM_WIDTH))
                            .h(px(SPECTRUM_HEIGHT))
                            .border_1()
                            .border_color(self.theme.border)
                            .child(spectrum)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                    this.start_drag(Drag::Spectrum, event.position, cx)
                                }),
                            ),
                    )
                    .child(
                        div()
                            .id("color-lightness")
                            .w(px(BAR_WIDTH + 10.0))
                            .h(px(SPECTRUM_HEIGHT))
                            .child(bar)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                    this.start_drag(Drag::Lightness, event.position, cx)
                                }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .child(self.field_group(
                        &[
                            Field::Channel(Channel::Hue),
                            Field::Channel(Channel::Saturation),
                            Field::Channel(Channel::Lightness),
                            Field::Hex,
                        ],
                        window,
                        cx,
                    ))
                    .child(self.field_group(
                        &[
                            Field::Channel(Channel::Red),
                            Field::Channel(Channel::Green),
                            Field::Channel(Channel::Blue),
                        ],
                        window,
                        cx,
                    )),
            )
    }

    /// `fields` one below the other, their labels in a column as wide as the longest.
    fn field_group(&self, fields: &[Field], window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let label = |field: Field| match field {
            Field::Channel(channel) => self.texts.channel(channel),
            Field::Hex => "#".into(),
        };
        let labels = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .text_color(self.theme.text_secondary)
            .children(fields.iter().map(|field| {
                div()
                    .flex()
                    .items_center()
                    .h(px(FIELD_HEIGHT))
                    .child(label(*field))
            }));
        let inputs = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(fields.iter().map(|field| {
                let width = match field {
                    Field::Channel(_) => FIELD_WIDTH,
                    Field::Hex => FIELD_WIDTH + 16.0,
                };
                self.field(*field, window, cx).w(px(width))
            }));
        div().flex().gap(px(6.0)).child(labels).child(inputs)
    }

    fn field(
        &self,
        field: Field,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = &self.theme;
        let handle = self.fields.of(field).clone();
        let focused = handle.is_focused(window);
        let text = match &self.draft {
            Some(draft) if draft.field == field => draft.text.clone(),
            _ => field.text(&self.state),
        };
        let caret = focused.then(|| div().w(px(1.0)).h(px(14.0)).bg(theme.text));
        let focus = handle.clone();
        let element = div()
            .id(field.id())
            .track_focus(&handle)
            .flex()
            .items_center()
            .h(px(FIELD_HEIGHT))
            .pl(px(5.0))
            .rounded(theme.radius)
            .bg(theme.field)
            .border_1()
            .border_color(if focused { theme.accent } else { theme.border })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .overflow_hidden()
                    .child(text)
                    .children(caret),
            )
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&focus, cx)
            })
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                this.field_key(field, event, cx)
            }));
        match field {
            Field::Channel(channel) => element
                .on_scroll_wheel(cx.listener(move |this, event: &ScrollWheelEvent, _, cx| {
                    this.field_wheel(channel, event, cx)
                }))
                .child(self.spin_buttons(channel, cx)),
            Field::Hex => element,
        }
    }

    /// The up and down arrows at the right end of a number field.
    fn spin_buttons(&self, channel: Channel, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let arrow = |up: bool, cx: &mut Context<Self>| {
            let color = theme.text_secondary;
            div()
                .id(SharedString::from(format!("color-spin-{channel:?}-{up}")))
                .flex_1()
                .w(px(14.0))
                .hover({
                    let hover = theme.hover;
                    move |style| style.bg(hover)
                })
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| paint_arrow(bounds, up, color, window),
                    )
                    .size_full(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.change(|state| channel.step(state, if up { 1 } else { -1 }), cx);
                    }),
                )
        };
        div()
            .flex()
            .flex_col()
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .child(arrow(true, cx))
            .child(arrow(false, cx))
    }

    fn preview(&self) -> impl IntoElement {
        let theme = &self.theme;
        let label = |text: SharedString| {
            div()
                .w_full()
                .text_center()
                .text_color(theme.text_secondary)
                .child(text)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(label(self.texts.new.clone()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(64.0))
                    .border_1()
                    .border_color(theme.border)
                    .child(div().flex_1().bg(self.state.rgb().to_rgba()))
                    .child(div().flex_1().bg(self.current.to_rgba())),
            )
            .child(label(self.texts.current.clone()))
    }

    fn close_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let color = theme.text_secondary;
        let hover = theme.hover;
        div()
            .id("color-close")
            .size(px(24.0))
            .rounded(theme.radius)
            .hover(move |style| style.bg(hover))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| paint_cross(bounds, color, window),
                )
                .size_full(),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
    }

    /// Follows the mouse anywhere in the window while the spectrum or the lightness bar is dragged.
    fn drag_tracker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let moved = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        moved
                            .update(cx, |this, cx| this.drag_to(event.position, cx))
                            .ok();
                    }
                });
                let released = view;
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() {
                        released.update(cx, |this, cx| this.end_drag(cx)).ok();
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

impl Render for ColorDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(draft) = &self.draft
            && !self.fields.of(draft.field).is_focused(window)
        {
            self.draft = None;
        }
        let theme = self.theme.clone();
        let page = match self.tab {
            DialogTab::Standard => self.standard_page(cx).into_any_element(),
            DialogTab::Custom => self.custom_page(window, cx).into_any_element(),
        };
        let ok = self
            .button(Button::Ok, self.texts.ok.clone(), true, window)
            .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
        let cancel = self
            .button(Button::Cancel, self.texts.cancel.clone(), false, window)
            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)));
        let pick = self.can_pick.then(|| {
            self.button(Button::Pick, self.texts.pick.clone(), false, window)
                .mt(px(8.0))
                .on_click(cx.listener(|this, _, _, cx| this.pick_from_screen(cx)))
        });
        div()
            .id("color-dialog")
            .key_context("ColorDialog")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .relative()
            .flex()
            .flex_col()
            .p(px(14.0))
            .gap(px(10.0))
            .rounded(theme.radius * 2.0)
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .shadow_lg()
            .text_color(theme.text)
            .text_size(theme.font_size)
            .when(self.drag.is_some(), |dialog| {
                dialog.child(self.drag_tracker(cx))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(theme.title_size)
                            .child(self.texts.title.clone()),
                    )
                    .child(self.close_button(cx)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .pl(px(8.0))
                                    .child(self.tab_header(DialogTab::Standard, window, cx))
                                    .child(self.tab_header(DialogTab::Custom, window, cx)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .w(px(PAGE_WIDTH))
                                    .h(px(PAGE_HEIGHT))
                                    .p(px(10.0))
                                    .bg(theme.panel)
                                    .border_1()
                                    .border_color(theme.border)
                                    .rounded(theme.radius)
                                    .child(
                                        div()
                                            .text_color(theme.text_secondary)
                                            .child(self.texts.colors.clone()),
                                    )
                                    .child(page),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(SIDE_WIDTH))
                            .pt(px(24.0))
                            .gap(px(8.0))
                            .child(ok)
                            .child(cancel)
                            .children(pick)
                            .child(div().flex_1())
                            .child(self.preview()),
                    ),
            )
    }
}

/// `left` mixed with `right` by `amount` (0: all `left`).
fn mix(left: Rgba, right: Rgba, amount: f32) -> Rgba {
    let blend = |from: f32, to: f32| from + (to - from) * amount;
    Rgba {
        r: blend(left.r, right.r),
        g: blend(left.g, right.g),
        b: blend(left.b, right.b),
        a: blend(left.a, right.a),
    }
}

/// Fills the polygon through `corners`, or with `stroke` draws its outline that wide.
fn paint_polygon(
    corners: &[Point<Pixels>],
    stroke: Option<Pixels>,
    color: impl Into<Hsla>,
    window: &mut Window,
) {
    let Some((first, rest)) = corners.split_first() else {
        return;
    };
    let mut builder = match stroke {
        Some(width) => PathBuilder::stroke(width),
        None => PathBuilder::fill(),
    };
    builder.move_to(*first);
    for corner in rest {
        builder.line_to(*corner);
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, Background::from(color.into()));
    }
}

/// The spectrum: hue from left to right, saturation from the top (full) to the bottom (gray), with a ring at `hsl`.
fn paint_spectrum(bounds: Bounds<Pixels>, hsl: Hsl, window: &mut Window) {
    let part = bounds.size.width / 6.0;
    for (index, pair) in HUES.windows(2).enumerate() {
        let origin = point(bounds.origin.x + part * index as f32, bounds.origin.y);
        let gradient = linear_gradient(
            90.0,
            linear_color_stop(gpui::rgb(pair[0]), 0.0),
            linear_color_stop(gpui::rgb(pair[1]), 1.0),
        );
        window.paint_quad(fill(
            Bounds::new(origin, size(part, bounds.size.height)),
            gradient,
        ));
    }
    let gray = gpui::rgb(0x808080);
    let fade = Rgba { a: 0.0, ..gray };
    window.paint_quad(fill(
        bounds,
        linear_gradient(
            180.0,
            linear_color_stop(fade, 0.0),
            linear_color_stop(gray, 1.0),
        ),
    ));
    let at = point(
        bounds.origin.x + bounds.size.width * (hsl.hue / 360.0),
        bounds.origin.y + bounds.size.height * (1.0 - hsl.saturation),
    );
    paint_ring(at, px(6.0), window);
}

/// A ring black outside and white inside, seen on any color.
fn paint_ring(center: Point<Pixels>, radius: Pixels, window: &mut Window) {
    for (grow, color) in [(px(1.0), 0x000000), (px(0.0), 0xFFFFFF)] {
        let outer = radius + grow;
        let bounds = Bounds::new(
            point(center.x - outer, center.y - outer),
            size(outer * 2.0, outer * 2.0),
        );
        window.paint_quad(quad(
            bounds,
            outer,
            gpui::transparent_black(),
            px(1.5),
            gpui::rgb(color),
            Default::default(),
        ));
    }
}

/// The lightness bar for the hue and saturation of `hsl`, white at the top, black at the bottom, with a triangle
/// pointing at `hsl`'s lightness from the right.
fn paint_lightness_bar(bounds: Bounds<Pixels>, hsl: Hsl, marker: Rgba, window: &mut Window) {
    let bar = Bounds::new(bounds.origin, size(px(BAR_WIDTH), bounds.size.height));
    let pure = Hsl {
        lightness: 0.5,
        ..hsl
    }
    .to_rgb()
    .to_rgba();
    let half = size(bar.size.width, bar.size.height / 2.0);
    let white = gpui::rgb(0xFFFFFF);
    let black = gpui::rgb(0x000000);
    window.paint_quad(fill(
        Bounds::new(bar.origin, half),
        linear_gradient(
            180.0,
            linear_color_stop(white, 0.0),
            linear_color_stop(pure, 1.0),
        ),
    ));
    window.paint_quad(fill(
        Bounds::new(point(bar.origin.x, bar.origin.y + half.height), half),
        linear_gradient(
            180.0,
            linear_color_stop(pure, 0.0),
            linear_color_stop(black, 1.0),
        ),
    ));
    let y = bar.origin.y + bar.size.height * (1.0 - hsl.lightness);
    let tip = bar.origin.x + bar.size.width + px(2.0);
    let corners = [
        point(tip, y),
        point(tip + px(7.0), y - px(5.0)),
        point(tip + px(7.0), y + px(5.0)),
    ];
    paint_polygon(&corners, Some(px(1.0)), marker, window);
}

/// A small triangle in the middle of `bounds`, pointing up or down.
fn paint_arrow(bounds: Bounds<Pixels>, up: bool, color: Rgba, window: &mut Window) {
    let center = bounds.center();
    let (half, height) = (px(3.5), px(2.0));
    let (tip, base) = if up {
        (center.y - height, center.y + height)
    } else {
        (center.y + height, center.y - height)
    };
    paint_polygon(
        &[
            point(center.x, tip),
            point(center.x + half, base),
            point(center.x - half, base),
        ],
        None,
        color,
        window,
    );
}

/// The X of the close button.
fn paint_cross(bounds: Bounds<Pixels>, color: Rgba, window: &mut Window) {
    let center = bounds.center();
    let arm = px(5.0);
    for (from, to) in [
        (
            point(center.x - arm, center.y - arm),
            point(center.x + arm, center.y + arm),
        ),
        (
            point(center.x - arm, center.y + arm),
            point(center.x + arm, center.y - arm),
        ),
    ] {
        let mut builder = PathBuilder::stroke(px(1.25));
        builder.move_to(from);
        builder.line_to(to);
        if let Ok(path) = builder.build() {
            window.paint_path(path, Background::from(Hsla::from(color)));
        }
    }
}
