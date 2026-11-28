//! The shelf as a window shows it, in the flyout under its command bar button or pinned as a panel in the right
//! column: a header (drag handle for everything, title and count, pin), the items by folder (each folder a header
//! that opens it, each item a row with its type's icon, dragged out alone, opened in its folder with a double
//! click, taken off with ×), and a footer with the target folder and the two actions. Items that no longer exist
//! are dimmed and struck through. Rows grow in and shrink away ([`super::motion`]).

use super::motion::{Group, Rows};
use crate::commands::Cmd;
use crate::drop::{DragSource, FileDrag};
use crate::shared::Shared;
use crate::theme::{self, Palette, metrics as m, mix};
use crate::toolbar::{self, Glyph};
use crate::widgets::Tooltip;
use filemar_core::shelf::ShelfItem;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use gpui::{
    AnyElement, App, ClickEvent, Context, EntityId, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    img, prelude::FluentBuilder as _, px,
};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Flyout,
    Panel,
}

/// The window a shelf view is in, as the view needs it: running a command, showing an item in its folder, the folder
/// the shelf's actions would go to. The window makes it with its own handle.
pub(crate) trait ShelfWindow {
    /// The window's view (an icon that is not ready yet draws it again when it is).
    fn id(&self) -> EntityId;
    fn command(&self, cmd: Cmd, window: &mut Window, cx: &mut App);
    /// Shows `folder` (with item `name` selected).
    fn reveal(&self, folder: PathBuf, name: Option<String>, window: &mut Window, cx: &mut App);
    /// Where the shelf's items would go (the folder shown in the window), if they can go there.
    fn target(&self, cx: &App) -> Option<PathBuf>;
}

pub(crate) struct ShelfView {
    pub(super) window: Rc<dyn ShelfWindow>,
    pub(crate) mode: Mode,
    rows: Rows,
    scroll: ScrollHandle,
    drag: FileDrag,
    /// What a drag starting now carries: the pressed row's item, or (from the header's handle) the whole shelf.
    drag_items: Vec<(PathBuf, bool)>,
}

impl DragSource for ShelfView {
    fn drag_items(&self, _: &App) -> (Vec<(PathBuf, bool)>, bool) {
        (self.drag_items.clone(), false)
    }

    fn is_shelf(&self) -> bool {
        true
    }
}

impl ShelfView {
    pub(crate) fn new(window: Rc<dyn ShelfWindow>) -> Self {
        ShelfView {
            window,
            mode: Mode::Flyout,
            rows: Rows::default(),
            scroll: ScrollHandle::new(),
            drag: FileDrag::new(),
            drag_items: Vec::new(),
        }
    }

    pub(super) fn command(&self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        self.window.command(cmd, window, cx);
    }

    /// The header: a handle that drags everything, with title and count, and the pin.
    fn header(&self, count: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let handle = div()
            .id("shelf-handle")
            .flex()
            .items_center()
            .gap(px(m::ICON_GAP))
            .flex_1()
            .min_w_0()
            .cursor_grab()
            .when(count > 0, |d| d.tooltip(Tooltip::text(t("shelf.drag_all_tip"))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, _, cx| {
                    let shelf = crate::shelf::get(cx);
                    view.drag_items =
                        shelf.items().iter().filter(|i| !crate::shelf::is_missing(i, cx)).map(item_pair).collect();
                }),
            )
            .when(count > 0, |d| {
                d.on_drag(self.drag.clone(), crate::drop::start_drag(cx.entity()))
                    .external_drag_payload::<FileDrag>(crate::drop::external_payload)
            })
            .child(toolbar::glyphs::icon(Glyph::Shelf, p.text, false))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(t("shelf.title")))
            .when(count > 0, |d| d.child(div().text_color(p.text_secondary).child(tn!("shelf.n_items", count, count))));
        let pinned = self.mode == Mode::Panel;
        let pin_tip = if pinned { t("shelf.unpin") } else { t("shelf.pin") };
        let pin = toolbar::Item::icon("shelf-pin", Glyph::Pin).checked(pinned).tooltip(toolbar::tooltip(
            pin_tip,
            Some(Cmd::PinShelf),
            cx,
        ));
        let pin = toolbar::button(pin, p).on_click(cx.listener(|view, _, window, cx| {
            view.command(Cmd::PinShelf, window, cx);
        }));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(m::TOOL_BUTTON + 4.0))
            .pl(px(m::SHELF_PAD))
            .pr(px(4.0))
            .child(handle)
            .child(pin)
            .into_any_element()
    }

    /// The empty shelf: what it is for and how things get onto it.
    fn empty(&self, p: &Palette) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .p(px(m::SHELF_PAD * 2.0))
            .text_center()
            .child(toolbar::glyphs::icon(Glyph::Shelf, p.text_tertiary, false))
            .child(div().text_color(p.text_secondary).child(t("shelf.empty")))
            .child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_tertiary).child(t("shelf.empty_hint")))
            .into_any_element()
    }

    /// One folder's header and rows.
    fn group(
        &self,
        group: &Group,
        now: f64,
        duration: f32,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let size = group.rows.iter().map(|&r| self.rows.shown[r].size.get(now, duration)).fold(0.0, f32::max);
        let folder = group.folder.clone();
        let name = folder_name(&folder);
        let header = div()
            .id(SharedString::from(format!("shelf-folder-{}", folder.to_string_lossy())))
            .flex()
            .items_center()
            .h(px(m::SHELF_GROUP_HEIGHT * size))
            .overflow_hidden()
            .px(px(m::SHELF_PAD))
            .text_size(px(m::FONT_SMALL))
            .text_color(p.text_secondary)
            .cursor_pointer()
            .hover(|s| s.underline())
            .tooltip(Tooltip::text(folder.to_string_lossy().into_owned()))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.window.reveal(folder.clone(), None, window, cx);
            }))
            .child(div().min_w_0().whitespace_nowrap().text_ellipsis_middle().child(name));
        let mut el = div().flex().flex_col().child(header);
        for &r in &group.rows {
            el = el.child(self.row(r, now, duration, p, window, cx));
        }
        el.into_any_element()
    }

    fn row(
        &self,
        index: usize,
        now: f64,
        duration: f32,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = &self.rows.shown[index];
        let size = row.size.get(now, duration);
        let item = row.item.clone();
        let missing = crate::shelf::is_missing(&item, cx);
        let icon = self.icon(&item, window, cx);
        let tip = if missing {
            tf!("shelf.missing_tip", item.path.to_string_lossy())
        } else {
            item.path.to_string_lossy().into_owned()
        };
        let hover = mix(p.popup, p.text, 0.07);
        let remove = {
            let path = item.path.clone();
            div()
                .id("shelf-remove")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(22.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .text_color(p.text_secondary)
                .opacity(0.0)
                .group_hover("shelf-row", |s| s.opacity(1.0))
                .hover(move |s| s.bg(mix(p.popup, p.text, 0.14)).text_color(p.text))
                .tooltip(Tooltip::text(t("shelf.remove_tip")))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| crate::shelf::remove(std::slice::from_ref(&path), cx))
                .child("×")
        };
        let pressed = item.clone();
        let opened = item.clone();
        div()
            .id(SharedString::from(format!("shelf-row-{}", item.path.to_string_lossy())))
            .group("shelf-row")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(m::ICON_GAP))
            .h(px(m::SHELF_ROW_HEIGHT * size))
            .opacity(size)
            .overflow_hidden()
            .mx(px(4.0))
            .pl(px(m::SHELF_PAD + 2.0))
            .pr(px(4.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .hover(move |s| s.bg(hover))
            .tooltip(Tooltip::text(tip))
            .when(!missing, |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, _, _| view.drag_items = vec![item_pair(&pressed)]),
                )
                .on_drag(self.drag.clone(), crate::drop::start_drag(cx.entity()))
                .external_drag_payload::<FileDrag>(crate::drop::external_payload)
            })
            .on_click(cx.listener(move |view, e: &ClickEvent, window, cx| {
                if e.click_count() == 2 {
                    let (folder, name) = (opened.folder().to_path_buf(), opened.name());
                    view.window.reveal(folder, Some(name), window, cx);
                }
            }))
            .child(div().flex_none().size(px(m::ICON_SMALL)).when_some(icon, |d, icon| d.child(icon)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis_middle()
                    .when(missing, |d| d.line_through().text_color(p.text_tertiary))
                    .child(item.name()),
            )
            .child(remove)
            .into_any_element()
    }

    /// The item's type icon from the icon cache; `None` while it is made (the window is drawn again then).
    fn icon(&self, item: &ShelfItem, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::icons::Icons::ensure(cx);
        let px_size = (m::ICON_SMALL * window.scale_factor()).round() as u32;
        let ext = if item.dir {
            String::new()
        } else {
            item.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
        };
        let id = self.window.id();
        let icon = gpui::BorrowAppContext::update_global::<crate::icons::Icons, _>(cx, |icons, _| {
            let icon = icons.type_icon(&ext, item.dir, px_size);
            if icon.is_none() {
                icons.wait_window(id);
            }
            icon
        })?;
        Some(img(icon.image).size(px(m::ICON_SMALL)).into_any_element())
    }
}

impl ShelfView {
    /// How tall the view wants to be for the shelf as it is (the flyout takes this, up to its share of the window).
    pub(crate) fn wanted_height(&self, cx: &App) -> f32 {
        let shelf = crate::shelf::get(cx);
        let header = m::TOOL_BUTTON + 4.0;
        if shelf.is_empty() {
            return header + EMPTY_HEIGHT;
        }
        let groups = shelf.groups(filemar_platform::current().path_case()).len() as f32;
        let rows = groups * m::SHELF_GROUP_HEIGHT + shelf.len() as f32 * m::SHELF_ROW_HEIGHT + 4.0;
        let note = if crate::shelf::missing_count(cx) > 0 { FOOTER_LINE + FOOTER_GAP } else { 0.0 };
        let footer = 2.0 * m::SHELF_PAD + FOOTER_LINE + FOOTER_GAP + m::CONTROL_HEIGHT + note + 1.0;
        header + rows + footer
    }
}

/// Height of the empty shelf's text, of a line of small text in the footer, and the gap between footer lines.
const EMPTY_HEIGHT: f32 = 150.0;
pub(super) const FOOTER_LINE: f32 = 18.0;
pub(super) const FOOTER_GAP: f32 = 8.0;

impl Render for ShelfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = &Shared::get(cx).settings();
        let p = theme::palette(settings.theme, window);
        let duration = crate::anim::duration(m::MOTION_MOVE, settings);
        let case = filemar_platform::current().path_case();
        let now = crate::anim::now();
        let items = crate::shelf::get(cx).items().to_vec();
        self.rows.sync(&items, now, duration);
        if self.rows.moving(now, duration) {
            crate::anim::request_frame(window, cx);
        }
        let count = items.len();
        let mut body: Vec<AnyElement> = Vec::new();
        for group in self.rows.groups(case) {
            body.push(self.group(&group, now, duration, p, window, cx));
        }
        let content = if self.rows.shown.is_empty() {
            self.empty(p)
        } else {
            crate::widgets::scroll::scroll_area("shelf-scroll", &self.scroll, body, 0.0, p)
                .pb(px(4.0))
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .text_color(p.text)
            .child(self.header(count, p, cx))
            .child(content)
            .when(count > 0, |d| d.child(self.footer(count, p, cx)))
    }
}

/// The folder's name for a caption: its last part, or the whole path for a root.
pub(super) fn folder_name(folder: &Path) -> String {
    folder.file_name().map_or_else(|| folder.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
}

fn item_pair(item: &ShelfItem) -> (PathBuf, bool) {
    (item.path.clone(), item.dir)
}
