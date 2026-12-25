//! The shelf as a window shows it, in the flyout under its command bar button or pinned as a panel in the right
//! column: a header (drag handle for everything, title and count, pin), the items by folder (each folder a header
//! that opens it, each item a row with its type's icon, dragged out alone, opened in its folder with a double
//! click, taken off with ×), and a footer with the target folder and the two actions. Items that no longer exist
//! are dimmed and struck through. Rows grow in and shrink away ([`super::motion`]).

use super::footer::{FOOTER_GAP, FOOTER_LINE, folder_name, footer};
use super::motion::{Group, RowIx, Rows};
use super::window::{Mode, ShelfWindow};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::drop::{DragSource, Dragged, FileDrag};
use crate::toolbar::{self, Glyph};
use crate::widgets::Tooltip;
use filemar_core::shelf::ShelfItem;
use filemar_fs::path::{Item, Place};
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::surface::{Ground, Pick, Role, State, Surfaced as _};
use filemar_ui_base::theme::{self, Palette, metrics as m};
use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    img, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

pub(crate) struct ShelfView {
    window: Rc<dyn ShelfWindow>,
    mode: Mode,
    rows: Rows,
    scroll: ScrollHandle,
    drag: FileDrag,
    /// What a drag starting now carries: the pressed row's item, or (from the header's handle) the whole shelf.
    drag_items: Vec<Item>,
}

impl DragSource for ShelfView {
    fn dragged(&self, _: &App) -> Dragged {
        Dragged::shelf(self.drag_items.clone())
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

    /// How the window shows the view.
    pub(crate) fn mode(&self) -> Mode {
        self.mode
    }

    pub(crate) fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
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
                    view.drag_items = shelf
                        .items()
                        .iter()
                        .filter(|i| !crate::shelf::is_missing(&i.path, cx))
                        .map(ShelfItem::item)
                        .collect();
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
        let pin = toolbar::Item::icon("shelf-pin", Glyph::Pin)
            .checked(pinned)
            .tooltip(crate::commands::Command::get(Cmd::PinShelf).tooltip_as(pin_tip, cx));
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
        let size = group.rows.iter().map(|&r| self.rows.row(r).size.get(now, duration)).fold(0.0, f32::max);
        // The roots on the shelf lie in This PC.
        let folder = group.folder.clone().map_or(Place::ThisPc, Place::from);
        let name = folder_name(&folder);
        let tip = group.folder.as_ref().map_or_else(|| name.clone(), ToString::to_string);
        let header = div()
            .id(SharedString::from(format!("shelf-folder-{tip}")))
            .flex()
            .items_center()
            .h(px(m::SHELF_GROUP_HEIGHT * size))
            .overflow_hidden()
            .px(px(m::SHELF_PAD))
            .text_size(px(m::FONT_SMALL))
            .text_color(p.text_secondary)
            .cursor_pointer()
            .hover(|s| s.underline())
            .tooltip(Tooltip::text(tip))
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
        ix: RowIx,
        now: f64,
        duration: f32,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = self.rows.row(ix);
        let size = row.size.get(now, duration);
        let item = row.item.clone();
        let missing = crate::shelf::is_missing(&item.path, cx);
        let icon = self.icon(&item.item(), window, cx);
        let tip = if missing { tf!("shelf.missing_tip", item.path) } else { item.path.to_string() };
        let lit = p.surface(Role::RowButton(Ground::Popup), State::Hovered);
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
                .hover(move |s| lit.tint(s).text_color(p.text))
                .tooltip(Tooltip::text(t("shelf.remove_tip")))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| crate::shelf::remove(std::slice::from_ref(&path), cx))
                .child("×")
        };
        let pressed = item.item();
        let opened = item.clone();
        div()
            .id(SharedString::from(format!("shelf-row-{}", item.path)))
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
            .hovering(Role::Row(Ground::Popup, Pick::Unpicked), p)
            .tooltip(Tooltip::text(tip))
            .when(!missing, |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, _, _| view.drag_items = vec![pressed.clone()]),
                )
                .on_drag(self.drag.clone(), crate::drop::start_drag(cx.entity()))
                .external_drag_payload::<FileDrag>(crate::drop::external_payload)
            })
            .on_click(cx.listener(move |view, e: &ClickEvent, window, cx| {
                if e.click_count() == 2 {
                    // A root on the shelf lies in This PC, named by its whole path there.
                    let folder = opened.folder().map_or(Place::ThisPc, Place::from);
                    let name = match (opened.path.file_name(), opened.path.local()) {
                        (Some(name), _) => Some(name.to_os_string()),
                        (None, root) => root.map(|root| root.as_os_str().to_os_string()),
                    };
                    view.window.reveal(folder, name, window, cx);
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
                    .child(item.item().name().into_owned()),
            )
            .child(remove)
            .into_any_element()
    }

    /// The item's type icon from the icon cache; `None` while it is made (the window is drawn again then).
    fn icon(&self, item: &Item, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let px_size = (m::ICON_SMALL * window.scale_factor()).round() as u32;
        let ty = item.file_type();
        let id = self.window.id();
        let icon = gpui::BorrowAppContext::update_global::<crate::icons::Icons, _>(cx, |icons, _| {
            let icon = icons.type_icon(&ty, px_size);
            if icon.is_none() {
                icons.wait_window(id);
            }
            icon
        })?;
        Some(img(icon.image).size(px(m::ICON_SMALL)).into_any_element())
    }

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

/// Height of the empty shelf's text.
const EMPTY_HEIGHT: f32 = 150.0;

impl Render for ShelfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = SettingsStore::read(cx);
        let p = theme::palette(settings.appearance.theme, window, cx);
        let duration = filemar_ui_base::anim::duration(m::MOTION_MOVE, settings);
        let case = filemar_platform::current().path_case();
        let now = filemar_ui_base::anim::now();
        let items = crate::shelf::get(cx).items();
        let count = items.len();
        self.rows.sync(items, now, duration);
        if self.rows.moving(now, duration) {
            filemar_ui_base::anim::request_frame(window, cx);
        }
        let mut body: Vec<AnyElement> = Vec::new();
        for group in self.rows.groups(case) {
            body.push(self.group(&group, now, duration, p, window, cx));
        }
        let content = if self.rows.is_empty() {
            self.empty(p)
        } else {
            crate::widgets::scroll::scroll_y("shelf-scroll", &self.scroll, p)
                .flex_1()
                .min_h_0()
                .mb(px(4.0))
                .children(body)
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
            .when(count > 0, |d| d.child(footer(&self.window, count, p, cx)))
    }
}
