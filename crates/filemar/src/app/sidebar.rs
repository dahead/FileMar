//! The navigation pane of the window (state and rows in `crate::sidebar`): section headers that collapse with a
//! click, one row per location (the shown folder highlighted, click opens, middle click opens in a new tab, right
//! click for the menu), keyboard navigation while it has the focus (F6, arrows, Enter, Esc, F2 renames, Del deletes:
//! `side_rename.rs`), headers and the rows of the user's lists dragged to a new place (`side_drag.rs`), and the
//! splitter on its right edge that resizes it.

use super::Root;
use crate::glyphs::{self, Glyph};
use crate::shared::Shared;
use crate::sidebar::{Entry, Row, Section, SideAction};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::Tooltip;
use crate::widgets::cursor::{Move, page_rows};
use filemar_core::i18n::t;
use filemar_core::place::PlaceKind;
use gpui::{
    AnyElement, Context, CursorStyle, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

impl Root {
    pub(super) fn sidebar_pane(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shared = Shared::get(cx);
        let locations = shared.locations.get().map(Vec::as_slice);
        let net = shared.network.snapshot();
        let runs = &shared.session.sync_runs;
        let sources = crate::sidebar::Sources { locations, net: &net, case: shared.platform.path_case(), runs };
        self.chrome.sidebar.sync(&shared.settings, shared.settings_version, &sources);
        if locations.is_none() && !self.chrome.sidebar.waiting {
            // The locations are read in the background: look again shortly.
            self.chrome.sidebar.waiting = true;
            cx.spawn(async move |root, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                let _ = root.update(cx, |root, cx| {
                    root.chrome.sidebar.waiting = false;
                    cx.notify();
                });
            })
            .detach();
        }
        let case = shared.platform.path_case();
        self.read_tree_folders(cx);
        let current = self.tabs.active_tab().path().to_path_buf();
        let focused = self.chrome.sidebar_focus.is_focused(window);
        let zoom = Shared::get(cx).settings.sidebar_zoom;
        let root = cx.weak_entity();
        let mut list = div()
            .id("sidebar_rows")
            .track_scroll(&self.chrome.sidebar_scroll)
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
        for (index, entry) in self.chrome.sidebar.entries.iter().enumerate() {
            match entry {
                Entry::Header(section) => {
                    list = list.child(self.section_header(*section, index, zoom, p, cx));
                    child += 1;
                }
                Entry::Row(row) if !self.chrome.sidebar.collapsed.contains(&row.section) => {
                    let is_current = case.same_path(&row.path, &current);
                    let highlighted = self.chrome.sidebar.focus == Some(visible);
                    if highlighted {
                        reveal = Some(child);
                    }
                    let row = row.clone();
                    let highlighted = focused && highlighted;
                    list = list.child(self.side_row(&row, index, is_current, highlighted, zoom, p, window, cx));
                    visible += 1;
                    child += 1;
                }
                Entry::Empty(section) if !self.chrome.sidebar.collapsed.contains(section) => {
                    list = list.child(self.empty_section_row(*section, index, zoom, p, cx));
                    child += 1;
                }
                Entry::Row(_) | Entry::Empty(_) => {}
            }
        }
        if std::mem::take(&mut self.chrome.sidebar_reveal)
            && let Some(child) = reveal
        {
            self.chrome.sidebar_scroll.scroll_to_item(child);
        }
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
                cx.listener(|root, _, _, cx| {
                    cx.stop_propagation();
                    root.chrome.sidebar.resizing = true;
                    cx.notify();
                }),
            );
        div()
            .id("sidebar")
            .track_focus(&self.chrome.sidebar_focus)
            .key_context("Sidebar")
            .on_key_down(cx.listener(Self::sidebar_key))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.chrome.sidebar_width))
            .h_full()
            .bg(p.content)
            .border_r_1()
            .border_color(p.divider)
            .text_size(px(m::FONT_BODY * zoom))
            .child(list)
            .child(crate::widgets::wheel_zoom::ctrl_wheel(move |larger, _, cx| {
                let _ = root.update(cx, |root, cx| root.zoom_sidebar(larger, cx));
            }))
            .child(splitter)
            .into_any_element()
    }

    fn section_header(
        &self,
        section: Section,
        index: usize,
        zoom: f32,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let collapsed = self.chrome.sidebar.collapsed.contains(&section);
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
            .on_click(cx.listener(move |root, _, _, cx| {
                root.chrome.sidebar.toggle(section);
                cx.notify();
            }))
            .child(glyphs::glyph(if collapsed { Glyph::Right } else { Glyph::Down }, 10.0 * zoom, p.text_secondary))
            .child(t(section.title()))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let entries = root.section_menu(section, cx);
                    root.open_menu(entries, e.position, window, cx);
                }),
            );
        self.draggable_header(header, section, p, cx).into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn side_row(
        &self,
        row: &Row,
        index: usize,
        current: bool,
        focused: bool,
        zoom: f32,
        p: &'static Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let icon_size = m::ICON_SMALL * zoom;
        // Like the list and the tabs: a subfolder shows the color of its nearest colored ancestor.
        let colors = &Shared::get(cx).settings.folder_colors;
        let color = if row.file || colors.is_empty() { None } else { colors.inherited(&row.path) };
        // A folder color the user chose paints over a folder-shaped place (the red Downloads stays red).
        // A favorite or an expanded subfolder that is a place (a drive, Downloads) shows that place's icon too.
        let by_path = !row.file && (row.sub || row.section == crate::sidebar::Section::Favorites);
        let place = row.place.or_else(|| by_path.then(|| Shared::get(cx).places().0.of(&row.path)).flatten());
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
        if row.dim {
            icon_color.a = 0.45;
        }
        let opacity = if row.dim { 0.45 } else { 1.0 };
        let icon = match cached {
            // A tag: its color as a dot, like the dots in the lists and menus.
            _ if row.tag.is_some() => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(10.0 * zoom))
                        .rounded_full()
                        .when_some(row.tag, |d, c| d.bg(crate::tabs::menu::rgb(c))),
                )
                .into_any_element(),
            _ if row.saved_search => {
                crate::ops::look::Icon::Search.element(icon_size, p.text_secondary).into_any_element()
            }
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
            .when(row.unreachable, |d| d.child(super::side_marks::unreachable()))
            .children(super::side_marks::pair_mark(row, p));
        let expander = self.expander(row, index, zoom, p, cx);
        // Virtual folders have no path worth showing: their name says it.
        let mut tip = if row.is_virtual() { row.name.to_string() } else { row.path.to_string_lossy().into_owned() };
        if let Some((_, Some(remote))) = &row.network {
            tip.push('\n');
            tip.push_str(remote);
        }
        if let Some(tag) = row.cloud.as_ref().filter(|_| !row.sub) {
            super::side_marks::cloud_tip(&mut tip, tag, row.dim);
        }
        if row.unreachable {
            tip.push('\n');
            tip.push_str(t("sidebar.not_reachable"));
        } else if row.network.as_ref().is_some_and(|(connected, _)| !connected) {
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
        let drop_folder = (!row.unreachable && !row.file && !row.is_virtual()).then(|| row.path.clone());
        let file = row.file;
        let renaming = self.side_renaming(row);
        let label = self.side_row_label(row, zoom, p, window, cx);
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
            .when(self.menu.is_none() && !renaming, |d| d.tooltip(Tooltip::text(tip)))
            .when(!current, |d| {
                d.on_click(cx.listener(move |root, _, window, cx| root.side_action(open.clone(), window, cx)))
            })
            .when(!file, |d| {
                d.on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(move |root, _, window, cx| root.side_action(middle.clone(), window, cx)),
                )
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    let entries = root.side_menu(&menu_row, cx);
                    root.open_menu(entries, e.position, window, cx);
                }),
            )
            .child(expander)
            .child(icon)
            .child(label);
        let el = self.draggable_row(el, row, p, cx);
        let highlight = mix(p.content, p.accent, 0.28);
        let kind = crate::archive::kind_of(&row.path);
        match kind.name_in(&row.path).filter(|_| kind == PlaceKind::Tag) {
            // Items dropped on a tag get it.
            Some(tag) if row.tag.is_some() => crate::drop::tag_target(el, tag.to_owned(), highlight).into_any_element(),
            _ => crate::drop::target(el, drop_folder, highlight).into_any_element(),
        }
    }

    /// Whether `row` can expand into its subfolders: folders on this computer (not virtual, on a server or inside an
    /// archive, which the platform cannot list) not known to have none.
    pub(super) fn expandable(&self, row: &Row) -> bool {
        !row.file
            && !row.dim
            && !row.unreachable
            && row.action.is_none()
            && crate::archive::kind_of(&row.path).items_local()
            && !self.chrome.sidebar.tree.is_leaf(&row.path)
    }

    /// The chevron in front of a folder row that expands or collapses its subfolders.
    fn expander(&self, row: &Row, index: usize, zoom: f32, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let slot =
            div().id(("side_expand", index)).flex().flex_none().items_center().justify_center().size(px(12.0 * zoom));
        if !self.expandable(row) {
            return slot.into_any_element();
        }
        let open = self.chrome.sidebar.tree.is_expanded(row.section, &row.path);
        let (section, path) = (row.section, row.path.clone());
        slot.rounded(px(3.0))
            .hover(|s| s.bg(mix(p.content, p.text, 0.12)))
            .child(glyphs::glyph(if open { Glyph::Down } else { Glyph::Right }, 9.0 * zoom, p.text_secondary))
            .on_click(cx.listener(move |root, _, _, cx| {
                cx.stop_propagation();
                root.chrome.sidebar.tree.toggle(section, &path);
                cx.notify();
            }))
            .into_any_element()
    }

    /// A folder changed (the watcher): the tree's rows and the subfolder pickers follow.
    pub(crate) fn folder_contents_changed(
        &mut self,
        folder: &std::path::Path,
        entries: Option<&[std::ffi::OsString]>,
        cx: &mut Context<Self>,
    ) {
        if self.chrome.sidebar.tree.folder_changed(folder, entries) {
            cx.notify();
        }
    }

    /// Reads the subfolders of newly expanded folders on a worker; the rows follow when they are there.
    fn read_tree_folders(&mut self, cx: &mut Context<Self>) {
        let shared = Shared::get(cx);
        let (reader, hidden) = (shared.platform.dir_reader(), shared.settings.show_hidden);
        let (wanted, batch) = self.chrome.sidebar.tree.take_wanted(hidden);
        // The expanded folders are watched, so their rows follow what happens in them.
        let expanded = self.chrome.sidebar.tree.expanded_version;
        if self.chrome.sidebar.watched_version != expanded {
            self.chrome.sidebar.watched_version = expanded;
            let folders = self.chrome.sidebar.tree.watched();
            crate::watch::FolderWatch::watch_for_window(cx.weak_entity(), folders, cx);
        }
        if wanted.is_empty() {
            return;
        }
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("folder-tree".into()).spawn(move || {
            let read: Vec<_> = wanted.into_iter().map(|w| (w.read(reader.as_ref(), hidden), w.folder)).collect();
            let _ = tx.send(read);
        });
        cx.spawn(async move |root, cx| {
            let Ok(read) = rx.await else { return };
            let _ = root.update(cx, |root, cx| {
                for (names, folder) in read {
                    root.chrome.sidebar.tree.apply_read(folder, names, batch);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Gives the keyboard to the pane, starting at its first row (F6).
    /// One zoom step of the navigation pane (Ctrl+mouse wheel over it, Ctrl+Plus / Ctrl+Minus while it has the
    /// keyboard); saved in the settings.
    pub(super) fn zoom_sidebar(&mut self, larger: bool, cx: &mut Context<Self>) {
        gpui::BorrowAppContext::update_global::<Shared, _>(cx, |s, _| {
            if let Some(zoom) = filemar_core::zoom::pane_step(s.settings.sidebar_zoom, larger) {
                s.settings.sidebar_zoom = zoom;
                s.save_settings();
            }
        });
        cx.notify();
    }

    pub fn focus_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !Shared::get(cx).settings.show_sidebar || self.chrome.tab_only {
            return;
        }
        self.chrome.sidebar.focus = Some(0);
        self.chrome.sidebar_reveal = true;
        window.focus(&self.chrome.sidebar_focus, cx);
        cx.notify();
    }

    fn sidebar_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.side_command_key(e, window, cx) {
            cx.stop_propagation();
            return;
        }
        // The rename field keeps its keys (Up and Down move nothing here meanwhile).
        if self.chrome.side_rename.is_some() {
            return;
        }
        if let Some(mv) = Move::of_keystroke(&e.keystroke) {
            let zoom = Shared::get(cx).settings.sidebar_zoom;
            let page = page_rows(self.chrome.sidebar_scroll.bounds().size.height, m::SIDEBAR_ROW_HEIGHT * zoom);
            self.chrome.sidebar.move_focus(mv, page);
            self.chrome.sidebar_reveal = true;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let side = &mut self.chrome.sidebar;
        match e.keystroke.key.as_str() {
            // Explorer: Right expands the highlighted folder, Left collapses it.
            "right" | "left" => {
                let open = e.keystroke.key == "right";
                if let Some(row) = side.focused_row().cloned()
                    && (!open || self.expandable(&row))
                {
                    self.chrome.sidebar.tree.set_expanded(row.section, &row.path, open);
                }
            }
            // Enter is Open's key (`side_command_key`); Space opens too.
            "enter" | "space" => {
                if let Some(row) = side.focused_row().cloned() {
                    self.run_on_row(crate::commands::Cmd::Open, row, window, cx);
                }
            }
            "escape" => {
                side.focus = None;
                self.focus_list(window, cx);
            }
            _ => return,
        }
        self.chrome.sidebar_reveal = true;
        cx.stop_propagation();
        cx.notify();
    }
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
            icons.wait_window(weak);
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
            icons.wait_window(weak);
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
    Shared::get(cx).places().0.of(path).filter(|p| !(p.is_folder() && color.is_some()))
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
            icons.wait_window(weak);
        }
        icon
    })
}
