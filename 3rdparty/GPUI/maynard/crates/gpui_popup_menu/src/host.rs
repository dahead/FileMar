//! What menus need from the application around them ([`MenuHost`]): the colors they paint with in a window, their
//! sizes, the wording of a shortcut and the tooltip. The application sets its host once ([`set_menu_host`]); without
//! one menus paint in plain dark colors, word shortcuts as GPUI does and show plain tooltips.

use gpui::{
    AnyView, App, AppContext as _, BoxShadow, Context, Global, Hsla, IntoElement, Keystroke,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, Window, div, hsla, px,
};
use std::rc::Rc;
use std::time::Duration;

/// The colors a menu paints with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuColors {
    /// The menu's background.
    pub surface: Hsla,
    /// The line around the menu.
    pub border: Hsla,
    /// Separators.
    pub divider: Hsla,
    /// The line of light below a separator that makes it a groove; `None`: it is a plain line.
    pub divider_light: Option<Hsla>,
    pub text: Hsla,
    /// Hints (shortcuts, notes) and headers.
    pub secondary_text: Hsla,
    /// What cannot be chosen now.
    pub disabled_text: Hsla,
    /// The bar beside the current item and the ring of the highlighted color.
    pub accent: Hsla,
    /// Behind the highlighted entry.
    pub highlight: Hsla,
    /// The line around the highlighted entry; `None`: it has none.
    pub highlight_border: Option<Hsla>,
    /// Text, hint and icon of the highlighted entry; `None`: as in the others.
    pub highlight_text: Option<Hsla>,
    /// Behind the current item of a list.
    pub current: Hsla,
    /// A word's button in a row of choices.
    pub button: Hsla,
    /// A word's button while it is highlighted.
    pub button_highlight: Hsla,
}

impl Default for MenuColors {
    fn default() -> Self {
        let gray = |lightness: f32| hsla(0., 0., lightness, 1.);
        Self {
            surface: gray(0.15),
            border: gray(0.3),
            divider: gray(0.25),
            divider_light: None,
            text: gray(0.9),
            secondary_text: gray(0.6),
            disabled_text: gray(0.45),
            accent: hsla(0.58, 0.7, 0.55, 1.),
            highlight: gray(0.22),
            highlight_border: None,
            highlight_text: None,
            current: gray(0.19),
            button: gray(0.22),
            button_highlight: gray(0.32),
        }
    }
}

/// How check marks and the arrows of submenus are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuMarks {
    /// Thin lines, the arrows as quiet as a hint.
    #[default]
    Light,
    /// Bold check marks, and arrows as solid as the text.
    Solid,
}

/// The sizes of a menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuMetrics {
    /// The height of a row.
    pub row_height: Pixels,
    /// The least width of a menu.
    pub min_width: Pixels,
    /// How far an indented item starts in.
    pub indent: Pixels,
    /// Room between the menu's border and the ground of a highlighted row, at most 4 pixels. The text stays where it
    /// is.
    pub row_margin: Pixels,
    /// Room between the menu's border and the ends of a separator.
    pub divider_margin: Pixels,
    /// The corners of the menu.
    pub radius: Pixels,
    /// The corners of a highlighted row and of a word's button.
    pub row_radius: Pixels,
    pub marks: MenuMarks,
    /// The side of an item's icon.
    pub icon_size: Pixels,
    pub text_size: Pixels,
    /// Headers and the labels under icons.
    pub small_text_size: Pixels,
    /// How long the pointer rests on a submenu's entry before it opens, or on another entry before it closes.
    pub hover_delay: Duration,
}

impl Default for MenuMetrics {
    fn default() -> Self {
        Self {
            row_height: px(28.),
            min_width: px(220.),
            indent: px(16.),
            row_margin: px(4.),
            divider_margin: px(8.),
            radius: px(8.),
            row_radius: px(4.),
            marks: MenuMarks::default(),
            icon_size: px(16.),
            text_size: px(14.),
            small_text_size: px(12.),
            hover_delay: Duration::from_millis(400),
        }
    }
}

/// What the application gives its menus.
pub trait MenuHost: 'static {
    /// The colors in `window` now.
    fn colors(&self, window: &Window, cx: &App) -> MenuColors;

    /// The shadows around and inside a menu's box, for an application with its own; `None`: the usual soft one.
    fn shadows(&self, _: &Window, _: &App) -> Option<Vec<BoxShadow>> {
        None
    }

    /// The shadows of a word's button in a row of choices, `highlighted` or at rest.
    fn button_shadows(&self, _highlighted: bool, _: &Window, _: &App) -> Vec<BoxShadow> {
        Vec::new()
    }

    /// The sizes of a menu in `window` now.
    fn metrics(&self, window: &Window, cx: &App) -> MenuMetrics;

    /// The words for `keystroke` in a row's hint column, in the application's language.
    fn shortcut(&self, keystroke: &Keystroke, cx: &App) -> SharedString;

    /// The tooltip showing `text`.
    fn tooltip(&self, text: SharedString, window: &mut Window, cx: &mut App) -> AnyView;
}

struct HostGlobal(Rc<dyn MenuHost>);

impl Global for HostGlobal {}

/// Makes `host` the host of every menu.
pub fn set_menu_host(host: impl MenuHost, cx: &mut App) {
    cx.set_global(HostGlobal(Rc::new(host)));
}

/// The menus' host: the application's, or plain menus while it set none.
pub(crate) fn host(cx: &App) -> Rc<dyn MenuHost> {
    match cx.try_global::<HostGlobal>() {
        Some(host) => host.0.clone(),
        None => Rc::new(PlainMenus),
    }
}

/// Menus of an application that set no host.
struct PlainMenus;

impl MenuHost for PlainMenus {
    fn colors(&self, _: &Window, _: &App) -> MenuColors {
        MenuColors::default()
    }

    fn metrics(&self, _: &Window, _: &App) -> MenuMetrics {
        MenuMetrics::default()
    }

    fn shortcut(&self, keystroke: &Keystroke, cx: &App) -> SharedString {
        keystroke.display(cx.platform_info().os).to_string().into()
    }

    fn tooltip(&self, text: SharedString, _: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| PlainTooltip(text)).into()
    }
}

/// A tooltip of an application that set no menu host.
struct PlainTooltip(SharedString);

impl Render for PlainTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = MenuColors::default();
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(4.))
            .bg(colors.surface)
            .border_1()
            .border_color(colors.border)
            .text_color(colors.text)
            .child(self.0.clone())
    }
}
