//! The navigation pane of the window (state and rows in `crate::sidebar`): section headers that collapse with a click,
//! one row per location (the shown folder highlighted, click opens, middle click opens in a new tab, right click for
//! the menu), keyboard navigation while it has the focus (F6, arrows, Enter, Esc, F2 renames, Del deletes), headers and
//! the rows of the user's lists dragged to a new place, and the splitter on its right edge that resizes it. The
//! navigation pane part draws it; every handler calls the part through the window's `with_part`.

use super::Root;
use super::nav_pane;
use super::nav_pane::NavPane;
use super::part::{MenuRequest, WinCx, WindowRequest};
use crate::app_state::discovery::Discovery;
use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::glyphs::{self, Glyph};
use crate::network::NetworkMonitor;
use crate::sidebar::{Entry, Row, Section, SideAction};
use crate::widgets::Tooltip;
use crate::widgets::cursor::Move;
use filemar_fs::path::PlaceKind;
use filemar_i18n::t;
use filemar_ui_base::keys::Key;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

impl NavPane {
    /// The pane as the window's cached view draws it: the rows of every shown section, the keyboard
    /// highlight scrolled into view, the splitter.
    pub(super) fn render(&mut self, p: &'static Palette, wcx: &mut WinCx<'_, '_>) -> AnyElement {
        let settings = SettingsStore::read(wcx.cx);
        let locations = Discovery::get(wcx.cx).locations().get().map(Vec::as_slice);
        let net = NetworkMonitor::get(wcx.cx).snapshot();
        let runs = &SessionStore::read(wcx.cx).sync_runs;
        let running = crate::sync::running(wcx.cx);
        let case = filemar_platform::current().path_case();
        let sync_version = crate::sync::version(wcx.cx);
        let sources = crate::sidebar::Sources { locations, net: &net, case, runs, running: &running, sync_version };
        self.sidebar.sync(settings, SettingsStore::version(wcx.cx), &sources);
        // The locations are read in the background: look again shortly.
        if locations.is_none() && self.sidebar.begin_waiting() {
            wcx.cx
                .spawn_in(wcx.window, async move |root, cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                    let _ = root.update_in(cx, |root, window, cx| {
                        root.with_part(super::nav_pane::at, window, cx, |p, _| p.sidebar.end_waiting());
                        cx.notify();
                    });
                })
                .detach();
        }
        let case = filemar_platform::current().path_case();
        self.read_tree_folders(wcx.window, wcx.cx);
        let current = wcx.read.tabs().strip().active_tab().path().to_path_buf();
        let focused = self.sidebar_focus().is_focused(wcx.window);
        let zoom = SettingsStore::read(wcx.cx).layout.sidebar_zoom.get();
        let root = wcx.cx.weak_entity();
        let mut list = div()
            .id("sidebar_rows")
            .track_scroll(self.sidebar_scroll())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(6.0));
        let mut visible = 0usize;
        // Index of the next child of `list` (headers and shown rows), to scroll the highlighted row into view.
        let mut child = 0usize;
        let mut reveal = None;
        for (index, entry) in self.sidebar.entries().iter().enumerate() {
            match entry {
                Entry::Header(section) => {
                    list = list.child(section_header(self, *section, index, zoom, p, wcx));
                    child += 1;
                }
                Entry::Row(row) if !self.sidebar.is_collapsed(row.section) => {
                    let is_current = row.action.is_none() && case.same_path(&row.path, &current);
                    let highlighted = self.sidebar.focus() == Some(visible);
                    if highlighted {
                        reveal = Some(child);
                    }
                    let row = row.clone();
                    let highlighted = focused && highlighted;
                    list = list.child(side_row(self, &row, index, is_current, highlighted, zoom, p, wcx));
                    visible += 1;
                    child += 1;
                }
                Entry::Empty(section) if !self.sidebar.is_collapsed(*section) => {
                    list = list.child(super::side_empty::empty_section_row(*section, index, zoom, p, wcx.cx));
                    child += 1;
                }
                Entry::Row(_) | Entry::Empty(_) => {}
            }
        }
        self.scroll_to_revealed(reveal);
        let splitter = div()
            .id("sidebar_splitter")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(-3.0))
            .w(px(6.0))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                wcx.cx.listener(|root, _, window, cx| {
                    cx.stop_propagation();
                    root.with_part(nav_pane::at, window, cx, |pane, wcx| {
                        pane.sidebar.set_resizing(true);
                        wcx.request(WindowRequest::Notify);
                    });
                }),
            );
        div()
            .id("sidebar")
            .track_focus(self.sidebar_focus())
            .key_context("Sidebar")
            .on_key_down(wcx.cx.listener(|root, e: &KeyDownEvent, window, cx| {
                if root.with_part(nav_pane::at, window, cx, |pane, wcx| pane.key(e, wcx)) {
                    cx.stop_propagation();
                }
            }))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.sidebar_width()))
            .h_full()
            .bg(p.content)
            .border_r_1()
            .border_color(p.divider)
            .text_size(px(m::FONT_BODY * zoom))
            .child(list)
            .child(crate::widgets::wheel_zoom::ctrl_wheel(move |larger, _, cx| {
                let _ = root.update(cx, |_, cx| NavPane::zoom(larger, cx));
            }))
            .child(splitter)
            .into_any_element()
    }

    /// A key while the pane has the keyboard; true when it was taken. Commands on items (`Cmd::acts_on_items`) act on
    /// the highlighted row (asked with `WindowRequest::RunOnRow`: Rename, Delete, Cut, Copy, Paste, Copy path,
    /// Properties … what can run on it) and never reach the list's selection; while a row is renamed, the field keeps
    /// its text keys, Rename selects the next part of the name and every other such command does nothing. The pane's
    /// own keys: moving the highlight, Right / Left expanding and collapsing, Enter / Space opening, Esc giving the
    /// keyboard back to the list.
    pub(super) fn key(&mut self, e: &KeyDownEvent, wcx: &mut WinCx<'_, '_>) -> bool {
        match super::keyboard::item_command_key(self.is_renaming(), e, wcx.cx) {
            Some(Some(cmd)) => {
                if let Some(row) = self.sidebar.focused_row().cloned() {
                    wcx.request(WindowRequest::RunOnRow(cmd, row));
                }
                return true;
            }
            Some(None) => return true,
            None => {}
        }
        // The rename field keeps its keys (Up and Down move nothing here meanwhile).
        if self.is_renaming() {
            return false;
        }
        if let Some(mv) = Move::of_keystroke(&e.keystroke) {
            let zoom = SettingsStore::read(wcx.cx).layout.sidebar_zoom.get();
            self.move_sidebar_focus(mv, zoom);
            wcx.request(WindowRequest::Notify);
            return true;
        }
        match Key::of(&e.keystroke) {
            // Explorer: Right expands the highlighted folder, Left collapses it.
            Some(Key::ArrowRight | Key::ArrowLeft) => {
                let open = Key::of(&e.keystroke) == Some(Key::ArrowRight);
                if let Some(row) = self.sidebar.focused_row().cloned()
                    && (!open || self.expandable(&row))
                {
                    self.sidebar.tree_mut().set_expanded(row.section, &row.path, open);
                }
            }
            // Enter is Open's key (taken above as an item command's); Space opens too.
            Some(Key::Enter | Key::Space) => {
                if let Some(row) = self.sidebar.focused_row().cloned() {
                    wcx.request(WindowRequest::RunOnRow(Cmd::Open, row));
                }
            }
            Some(Key::Escape) => {
                self.sidebar.set_focus(None);
                wcx.request(WindowRequest::FocusList);
            }
            _ => return false,
        }
        self.reveal_sidebar();
        wcx.request(WindowRequest::Notify);
        true
    }

    /// A folder changed (the watcher): the tree's rows and the subfolder pickers follow.
    pub(super) fn folder_contents_changed(
        &mut self,
        folder: &std::path::Path,
        entries: Option<&[std::ffi::OsString]>,
        wcx: &mut WinCx<'_, '_>,
    ) {
        if self.sidebar.tree_mut().folder_changed(folder, entries) {
            wcx.request(WindowRequest::Notify);
        }
    }
}

/// A section's header: a click collapses or expands it, a right click opens its menu, a drag moves the section.
fn section_header(
    pane: &NavPane,
    section: Section,
    index: usize,
    zoom: f32,
    p: &'static Palette,
    wcx: &mut WinCx<'_, '_>,
) -> AnyElement {
    let collapsed = pane.sidebar.is_collapsed(section);
    let header = div()
        .id(("side_header", index))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px((m::SIDEBAR_ROW_HEIGHT - 4.0) * zoom))
        .pl(px(8.0))
        .mt(px(if index == 0 { 0.0 } else { 6.0 * zoom }))
        .text_size(px(m::FONT_SMALL * zoom))
        .text_color(p.text_secondary)
        .hover(|s| s.text_color(p.text))
        .on_click(wcx.cx.listener(move |root, _, window, cx| {
            root.with_part(nav_pane::at, window, cx, |pane, wcx| {
                pane.sidebar.toggle(section);
                wcx.request(WindowRequest::Notify);
            });
        }))
        .child(glyphs::glyph(if collapsed { Glyph::Right } else { Glyph::Down }, 10.0 * zoom, p.text_secondary))
        .child(t(section.title()))
        .on_mouse_down(
            MouseButton::Right,
            wcx.cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                root.with_part(nav_pane::at, window, cx, |pane, wcx| {
                    let entries = super::sidebar_menu::section_menu(&pane.sidebar, section, wcx.cx);
                    wcx.request(WindowRequest::Menu(MenuRequest::Entries(entries, e.position, None)));
                });
            }),
        );
    super::side_drag::draggable_header(header, section, p, wcx.cx).into_any_element()
}

#[allow(
    clippy::too_many_arguments,
    reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
)]
fn side_row(
    pane: &NavPane,
    row: &Row,
    index: usize,
    current: bool,
    focused: bool,
    zoom: f32,
    p: &'static Palette,
    wcx: &mut WinCx<'_, '_>,
) -> AnyElement {
    let (window, cx) = (&*wcx.window, &mut *wcx.cx);
    let icon_size = m::ICON_SMALL * zoom;
    // Like the list and the tabs: a subfolder shows the color of its nearest colored ancestor.
    let colors = &SettingsStore::read(cx).list.folder_colors;
    let color = if row.file || colors.is_empty() { None } else { colors.inherited(&row.path) };
    // A folder color the user chose paints over a folder-shaped place (the red Downloads stays red).
    // A favorite or an expanded subfolder that is a place (a drive, Downloads) shows that place's icon too.
    let by_path = !row.file && (row.sub || row.section == crate::sidebar::Section::Favorites);
    let place = row.place.or_else(|| {
        by_path.then(|| Discovery::get(cx).places_for(&NetworkMonitor::get(cx).snapshot()).0.of(&row.path)).flatten()
    });
    let place = place.filter(|place| !(place.is_folder() && color.is_some()));
    let cached = if row.file {
        cached_file_icon(&row.path, icon_size, window, cx)
    } else if let Some(place) = place {
        cached_place_icon(place, &row.path, icon_size, window, cx)
    } else {
        cached_folder_icon(color, icon_size, window, cx)
    };
    let folder = color.map(crate::tabs::menu::rgb);
    let mut icon_color = folder.unwrap_or_else(glyphs::folder_color);
    if row.state.dim {
        icon_color.a = 0.45;
    }
    let opacity = if row.state.dim { 0.45 } else { 1.0 };
    let icon = match cached {
        // A tag: its color as a dot, like the dots in the lists and menus.
        _ if row.tag.is_some() => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div().size(px(10.0 * zoom)).rounded_full().when_some(row.tag, |d, c| d.bg(crate::tabs::menu::rgb(c))),
            )
            .into_any_element(),
        _ if row.saved_search => crate::ops::look::Icon::Search.element(icon_size, p.text_secondary).into_any_element(),
        Some(icon) => gpui::img(icon.image).size(px(icon_size)).opacity(opacity).into_any_element(),
        None if row.file => div().size(px(icon_size)).into_any_element(),
        None if let Some(place) = place => {
            let line = gpui::Rgba { a: p.text_secondary.a * opacity, ..p.text_secondary };
            crate::icons::place_glyph::glyph(place, icon_size, icon_color, line)
        }
        None => glyphs::folder(icon_size, icon_color).into_any_element(),
    };
    let icon = div()
        .relative()
        .flex_none()
        .size(px(icon_size))
        .child(icon)
        .when(row.state.unreachable, |d| d.child(super::side_marks::unreachable()))
        .children(super::side_marks::pair_mark(row, p));
    let expander = expander(pane, row, index, zoom, p, cx);
    // Virtual folders have no path worth showing: their name says it.
    let mut tip = if row.is_virtual() { row.name.to_string() } else { row.path.to_string_lossy().into_owned() };
    if let Some((_, Some(remote))) = &row.state.network {
        tip.push('\n');
        tip.push_str(remote);
    }
    if let Some(tag) = row.cloud.as_ref().filter(|_| !row.sub) {
        super::side_marks::cloud_tip(&mut tip, tag, row.state.dim);
    }
    if row.state.unreachable {
        tip.push('\n');
        tip.push_str(t("sidebar.not_reachable"));
    } else if row.state.network.as_ref().is_some_and(|(connected, _)| !connected) {
        tip.push('\n');
        tip.push_str(t("sidebar.disconnected"));
    }
    let (open, menu_row) = (row.open_action(), row.clone());
    // A middle click opens the folder in a new tab; on a row that stands for an action it runs the action.
    let middle = match row.action {
        Some(_) => row.open_action(),
        None => SideAction::GoNewTab(row.path.clone()),
    };
    let fill = if current { Some(mix(p.content, p.accent, 0.18)) } else { None };
    // A file drag over the entry drops into that folder (not into a virtual folder or an unreachable location).
    let drop_folder = (!row.state.unreachable && !row.file && !row.is_virtual()).then(|| row.path.clone());
    let file = row.file;
    let renaming = pane.renaming(row);
    let label = pane.row_label(row, zoom, p, window, cx);
    let el = div()
        .id(("side_row", index))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(m::ICON_GAP * zoom))
        .h(px((m::SIDEBAR_ROW_HEIGHT - 2.0) * zoom))
        .mx(px(4.0))
        .my(px(1.0))
        .pl(px(2.0 + row.indent as f32 * m::SIDEBAR_INDENT * zoom))
        .pr(px(6.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .when_some(fill, |d, f| d.bg(f))
        .when(!current, |d| d.hover(|s| s.bg(mix(p.content, p.text, 0.08))))
        .when(focused, |d| d.border_1().border_color(p.accent))
        // No path tooltip over an open context menu.
        .when(!wcx.read.popup_open() && !renaming, |d| d.tooltip(Tooltip::text(tip)))
        .when(!current, |d| {
            d.on_click(cx.listener(move |root, _, window, cx| {
                root.with_part(nav_pane::at, window, cx, |p, wcx| p.act(open.clone(), wcx))
            }))
        })
        .when(!file, |d| {
            d.on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |root, _, window, cx| {
                    root.with_part(nav_pane::at, window, cx, |p, wcx| p.act(middle.clone(), wcx))
                }),
            )
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                root.with_part(nav_pane::at, window, cx, |pane, wcx| {
                    let entries = super::side_row_menu::row_menu(pane, &menu_row, wcx.read, wcx.cx);
                    wcx.request(WindowRequest::Menu(MenuRequest::Entries(entries, e.position, None)));
                });
            }),
        )
        .child(expander)
        .child(icon)
        .child(label);
    let el = super::side_drag::draggable_row(el, row, renaming, p, cx);
    let highlight = mix(p.content, p.accent, 0.28);
    let kind = crate::archive::kind_of(&row.path);
    match kind.name_in(&row.path).filter(|_| kind == PlaceKind::Tag) {
        // Items dropped on a tag get it.
        Some(tag) if row.tag.is_some() => crate::drop::tag_target(el, tag.to_owned(), highlight).into_any_element(),
        _ => crate::drop::target(el, drop_folder, highlight).into_any_element(),
    }
}

/// The chevron in front of a folder row that expands or collapses its subfolders.
fn expander(pane: &NavPane, row: &Row, index: usize, zoom: f32, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
    let slot =
        div().id(("side_expand", index)).flex().flex_none().items_center().justify_center().size(px(12.0 * zoom));
    if !pane.expandable(row) {
        return slot.into_any_element();
    }
    let open = pane.sidebar.tree().is_expanded(row.section, &row.path);
    let (section, path) = (row.section, row.path.clone());
    slot.rounded(px(3.0))
        .hover(|s| s.bg(mix(p.content, p.text, 0.12)))
        .child(glyphs::glyph(if open { Glyph::Down } else { Glyph::Right }, 9.0 * zoom, p.text_secondary))
        .on_click(cx.listener(move |root, _, window, cx| {
            cx.stop_propagation();
            root.with_part(nav_pane::at, window, cx, |pane, wcx| {
                pane.sidebar.tree_mut().toggle(section, &path);
                wcx.request(WindowRequest::Notify);
            });
        }))
        .into_any_element()
}

/// The system's folder icon (painted in `color`) from the icon cache, `size` points at the window's scale; `None`
/// while it is being made (the window is drawn again when it is ready) or when the system has none.
pub(super) fn cached_folder_icon(
    color: Option<filemar_core::folder_colors::Rgb>,
    size: f32,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<crate::icons::Icon> {
    crate::icons::Icons::ensure(cx);
    let px = (size * window.scale_factor()).round() as u32;
    let weak = cx.weak_entity();
    gpui::BorrowAppContext::update_global::<crate::icons::Icons, _>(cx, |icons, _| {
        let icon = match color {
            Some(color) => icons.folder_icon(color, px),
            None => icons.type_icon("", true, px),
        };
        if icon.is_none() {
            icons.wait_window(weak.entity_id());
        }
        icon
    })
}

/// The system's icon of a place (drive, user folder, This PC, trash) from the icon cache; `None` while it is being
/// made (the own glyph stands in) or when the system has none.
pub(super) fn cached_place_icon(
    place: filemar_platform::PlaceIcon,
    path: &std::path::Path,
    size: f32,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<crate::icons::Icon> {
    crate::icons::Icons::ensure(cx);
    let px = (size * window.scale_factor()).round() as u32;
    let weak = cx.weak_entity();
    gpui::BorrowAppContext::update_global::<crate::icons::Icons, _>(cx, |icons, _| {
        let icon = icons.place_icon(place, crate::icons::ItemAt::of(path), px);
        if icon.is_none() {
            icons.wait_window(weak.entity_id());
        }
        icon
    })
}

/// The icon of a folder shown by its path (tab, address bar): a place's own icon (a drive, Downloads), else the
/// folder icon in `color`; with the place, whose glyph stands in while the image is made.
pub(super) fn cached_path_icon(
    path: &std::path::Path,
    color: Option<filemar_core::folder_colors::Rgb>,
    size: f32,
    window: &Window,
    cx: &mut Context<Root>,
) -> (Option<filemar_platform::PlaceIcon>, Option<crate::icons::Icon>) {
    let place = path_place(path, color, cx);
    let icon = match place {
        Some(place) => cached_place_icon(place, path, size, window, cx),
        None => cached_folder_icon(color, size, window, cx),
    };
    (place, icon)
}

/// The place whose own icon a folder shown by its path gets; none for a folder-shaped place painted in `color`.
pub(super) fn path_place(
    path: &std::path::Path,
    color: Option<filemar_core::folder_colors::Rgb>,
    cx: &gpui::App,
) -> Option<filemar_platform::PlaceIcon> {
    Discovery::get(cx)
        .places_for(&NetworkMonitor::get(cx).snapshot())
        .0
        .of(path)
        .filter(|p| !(p.is_folder() && color.is_some()))
}

/// The icon of a favorite file (its type's icon) from the icon cache; `None` while it is being made.
fn cached_file_icon(
    path: &std::path::Path,
    size: f32,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<crate::icons::Icon> {
    crate::icons::Icons::ensure(cx);
    let px = (size * window.scale_factor()).round() as u32;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let weak = cx.weak_entity();
    gpui::BorrowAppContext::update_global::<crate::icons::Icons, _>(cx, |icons, _| {
        let icon = icons.type_icon(&ext, false, px);
        if icon.is_none() {
            icons.wait_window(weak.entity_id());
        }
        icon
    })
}
