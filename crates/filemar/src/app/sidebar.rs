//! The navigation pane of the window (state and rows in `crate::sidebar`): section headers that collapse with a
//! click, one row per location (the shown folder highlighted, click opens, middle click opens in a new tab, right
//! click for the menu), keyboard navigation while it has the focus (F6, arrows, Enter, Esc), and the splitter on its
//! right edge that resizes it.

use super::Root;
use crate::glyphs::{self, Glyph};
use crate::shared::Shared;
use crate::sidebar::{Entry, Row, Section, SideAction};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::Tooltip;
use filemar_core::i18n::t;
use filemar_plugin_api::abi::{ACTIVATE_DEFAULT, ACTIVATE_NEW_TAB, CAN_ACTIVATE, CAN_READ};
use gpui::{
    AnyElement, BorrowAppContext as _, Context, CursorStyle, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

impl Root {
    pub(super) fn sidebar_pane(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pins = Shared::get(cx).pins.snapshot();
        if pins.version != self.chrome.sidebar.pins_seen {
            self.chrome.sidebar.pins_seen = pins.version;
            if std::mem::take(&mut self.chrome.sidebar.pin_pending)
                && let Some(e) = pins.error.clone()
            {
                self.show_message(e, true, cx);
            }
        }
        let shared = Shared::get(cx);
        let locations = shared.locations.get().map(Vec::as_slice);
        let net = shared.network.snapshot();
        let marks = shared.bookmarks.active().then(|| shared.bookmarks.snapshot());
        let sources = crate::sidebar::Sources {
            locations,
            net: &net,
            pins: &pins,
            bookmarks: marks.as_deref(),
            places: &shared.plugins.places,
            case: shared.platform.path_case(),
        };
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
        let current = self.tabs.active_tab().path.to_string_lossy().into_owned();
        let focused = self.chrome.sidebar_focus.is_focused(window);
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
                    list = list.child(self.section_header(*section, index, p, cx));
                    child += 1;
                }
                Entry::PluginHeader(serial, title, key) => {
                    let (title, key) = (title.clone(), key.clone());
                    list = list.child(self.plugin_section_header(*serial, title, key, index, p, cx));
                    child += 1;
                }
                Entry::Row(row) if self.chrome.sidebar.row_visible(row) => {
                    let is_current = case.eq(&row.path.to_string_lossy(), &current);
                    let highlighted = self.chrome.sidebar.focus == Some(visible);
                    if highlighted {
                        reveal = Some(child);
                    }
                    let row = row.clone();
                    list = list.child(self.side_row(&row, index, is_current, focused && highlighted, p, window, cx));
                    visible += 1;
                    child += 1;
                }
                Entry::Row(_) => {}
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
            .text_size(px(m::FONT_BODY))
            .child(list)
            .children(self.sidebar_surface_panes(p, window, cx))
            .child(splitter)
            .into_any_element()
    }

    fn section_header(&self, section: Section, index: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.chrome.sidebar.collapsed.contains(&section);
        header_frame(index, p)
            .on_click(cx.listener(move |root, _, _, cx| {
                root.chrome.sidebar.toggle(section);
                cx.notify();
            }))
            .child(glyphs::glyph(if collapsed { Glyph::Right } else { Glyph::Down }, 10.0, p.text_secondary))
            .child(t(section.title()))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let entries = root.section_menu(section, cx);
                    root.open_menu(entries, e.position, window, cx);
                }),
            )
            .into_any_element()
    }

    /// The header of a plugin's section: collapses with a click; its menu moves the plugins' sections and hides it.
    fn plugin_section_header(
        &self,
        serial: u32,
        title: gpui::SharedString,
        key: String,
        index: usize,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let collapsed = self.chrome.sidebar.collapsed_plugins.contains(&serial);
        let menu_title = title.clone();
        header_frame(index, p)
            .on_click(cx.listener(move |root, _, _, cx| {
                root.chrome.sidebar.toggle_plugin(serial);
                cx.notify();
            }))
            .child(glyphs::glyph(if collapsed { Glyph::Right } else { Glyph::Down }, 10.0, p.text_secondary))
            .child(title)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let entries = root.plugin_section_menu(&key, &menu_title, cx);
                    root.open_menu(entries, e.position, window, cx);
                }),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn side_row(
        &self,
        row: &Row,
        index: usize,
        current: bool,
        focused: bool,
        p: &'static Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let color = if row.file { None } else { Shared::get(cx).settings.folder_colors.get(&row.path) };
        // A plugin's icon for drives of this kind (e.g. a disc for optical drives), or of a plugin's entry.
        let plugin_icon = match &row.plugin {
            Some(entry) => entry.icon.clone().or_else(|| entry.type_icon(&Shared::get(cx).plugins.view)),
            None => row.kind.filter(|_| !row.sub).and_then(|k| Shared::get(cx).plugins.view.drive_icon(k).cloned()),
        };
        let plugin_icon = plugin_icon.map(|set| set.at(m::ICON_SMALL, window.scale_factor(), p.dark));
        let dot = row.plugin.as_ref().filter(|e| e.icon.is_none()).and_then(|e| e.color(p.dark));
        let cached = match plugin_icon {
            Some(icon) => Some(icon),
            None if row.file => cached_file_icon(&row.path, window, cx),
            None => cached_folder_icon(color, window, cx),
        };
        let folder = color.map(crate::tabs::menu::rgb);
        let mut icon_color = folder.unwrap_or_else(glyphs::folder_color);
        if row.dim {
            icon_color.a = 0.45;
        }
        let opacity = if row.dim { 0.45 } else { 1.0 };
        let trash = filemar_core::virtual_folder::is_trash(&row.path);
        let icon = match cached {
            _ if trash => crate::toolbar::glyphs::icon(crate::toolbar::glyphs::Glyph::Delete, p.text_secondary, false)
                .into_any_element(),
            _ if dot.is_some() => color_dot(dot.unwrap_or(p.accent)).into_any_element(),
            Some(icon) => gpui::img(icon.image).size(px(m::ICON_SMALL)).opacity(opacity).into_any_element(),
            None if row.file => div().size(px(m::ICON_SMALL)).into_any_element(),
            None => glyphs::folder(m::ICON_SMALL, icon_color).into_any_element(),
        };
        let icon = div()
            .relative()
            .flex_none()
            .size(px(m::ICON_SMALL))
            .child(icon)
            .when(row.unreachable, |d| d.child(unreachable_mark()));
        let expander = self.expander(row, index, p, cx);
        // Virtual folders have no path worth showing: their name says it.
        let mut tip = if let Some(text) = row.plugin.as_ref().map(|e| &e.tooltip).filter(|t| !t.is_empty()) {
            text.to_string()
        } else if filemar_core::virtual_folder::is_virtual(&row.path) {
            row.name.to_string()
        } else {
            row.path.to_string_lossy().into_owned()
        };
        if let Some((_, Some(remote))) = &row.network {
            tip.push('\n');
            tip.push_str(remote);
        }
        if row.unreachable {
            tip.push('\n');
            tip.push_str(t("Not reachable"));
        } else if row.network.as_ref().is_some_and(|(connected, _)| !connected) {
            tip.push('\n');
            tip.push_str(t("Disconnected"));
        }
        let (go, tab, menu_row) = (row.path.clone(), row.path.clone(), row.clone());
        let fill = if current { Some(mix(p.content, p.accent, 0.18)) } else { None };
        // A file drag over the entry drops into that folder (not into a virtual folder or an unreachable location).
        let drop_folder = (!row.unreachable && !row.file && !filemar_core::virtual_folder::is_virtual(&row.path))
            .then(|| row.path.clone());
        let (file, favorite_node) = (row.file, crate::sidebar::PluginRow::favorite(row));
        // A node that is no container has nothing to show in the list: a click activates it where its type says
        // what that means (its plugin's activation, or contents filemar shows in a tab).
        let leaf = row.plugin.as_ref().filter(|e| e.inert()).map(|e| e.capabilities());
        let inert = leaf.is_some_and(|caps| caps & (CAN_ACTIVATE | CAN_READ) == 0);
        let el = div()
            .id(("side_row", index))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(m::ICON_GAP))
            .h(px(m::SIDEBAR_ROW_HEIGHT - 2.0))
            .mx(px(4.0))
            .my(px(1.0))
            .pl(px(2.0 + row.indent as f32 * m::SIDEBAR_INDENT))
            .pr(px(6.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .when_some(fill, |d, f| d.bg(f))
            .when(!current && !inert, |d| d.hover(|s| s.bg(mix(p.content, p.text, 0.08))))
            .when(focused, |d| d.border_1().border_color(p.accent))
            // No path tooltip over an open context menu.
            .when(self.menu.is_none(), |d| d.tooltip(Tooltip::text(tip)))
            .when(!current && !inert, |d| {
                d.on_click(cx.listener(move |root, _, window, cx| {
                    if let Some(caps) = leaf {
                        return root.activate_node(go.clone(), caps, ACTIVATE_DEFAULT, cx);
                    }
                    if favorite_node {
                        return root.open_node(go.clone(), window, cx);
                    }
                    let action = if file { SideAction::OpenFile(go.clone()) } else { SideAction::Go(go.clone()) };
                    root.side_action(action, window, cx)
                }))
            })
            .when(!file && !inert, |d| {
                d.on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(move |root, _, window, cx| match leaf {
                        Some(caps) => root.activate_node(tab.clone(), caps, ACTIVATE_NEW_TAB, cx),
                        None => root.side_action(SideAction::GoNewTab(tab.clone()), window, cx),
                    }),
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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(if row.dim { p.text_tertiary } else { p.text })
                    .child(row.name.clone()),
            );
        crate::drop::target(el, drop_folder, mix(p.content, p.accent, 0.28)).into_any_element()
    }

    /// Whether `row` can expand: into its subfolders (real folders not known to have none), or a plugin's node
    /// into the children the pane shows.
    pub(super) fn expandable(&self, row: &Row) -> bool {
        if let Some(plugin) = &row.plugin {
            return plugin.has_children;
        }
        !row.file
            && row.plugin.is_none()
            && !row.dim
            && !row.unreachable
            && !filemar_core::virtual_folder::is_virtual(&row.path)
            && !self.chrome.sidebar.tree.is_leaf(&row.path)
    }

    /// The chevron in front of a folder row that expands or collapses its subfolders.
    fn expander(&self, row: &Row, index: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let slot = div().id(("side_expand", index)).flex().flex_none().items_center().justify_center().size(px(12.0));
        if !self.expandable(row) {
            return slot.into_any_element();
        }
        let node = row.plugin.is_some();
        let tree = &self.chrome.sidebar.tree;
        let open = if node { tree.is_node_expanded(&row.path) } else { tree.is_expanded(row.section, &row.path) };
        let (section, path) = (row.section, row.path.clone());
        slot.rounded(px(3.0))
            .hover(|s| s.bg(mix(p.content, p.text, 0.12)))
            .child(glyphs::glyph(if open { Glyph::Down } else { Glyph::Right }, 9.0, p.text_secondary))
            .on_click(cx.listener(move |root, _, _, cx| {
                cx.stop_propagation();
                root.expand_side_row(section, &path, node, !open, cx);
                cx.notify();
            }))
            .into_any_element()
    }

    /// Expands (`open`) or collapses a row of the pane: a folder into its subfolders, a plugin's node (`node`)
    /// into its children, which its plugin is asked for.
    pub(super) fn expand_side_row(
        &mut self,
        section: Section,
        path: &std::path::Path,
        node: bool,
        open: bool,
        cx: &mut Context<Self>,
    ) {
        let tree = &mut self.chrome.sidebar.tree;
        if !node {
            tree.set_expanded(section, path, open);
        } else if tree.set_node_expanded(path, open) && open {
            cx.update_global::<Shared, _>(|shared, _| shared.plugins.expand_node(path));
        }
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
        let unread = std::mem::take(&mut self.chrome.sidebar.unread_nodes);
        if !unread.is_empty() {
            cx.defer(move |cx| {
                cx.update_global::<Shared, _>(|shared, _| {
                    unread.iter().for_each(|node| shared.plugins.expand_node(node))
                });
            });
        }
        let shared = Shared::get(cx);
        let (reader, hidden) = (shared.platform.dir_reader(), shared.settings.show_hidden);
        let wanted = self.chrome.sidebar.tree.take_wanted(hidden);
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
                    root.chrome.sidebar.tree.set_children(folder, names);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Gives the keyboard to the pane, starting at its first row (F6).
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
        let side = &mut self.chrome.sidebar;
        match e.keystroke.key.as_str() {
            "down" => side.move_focus(Some(1), false),
            "up" => side.move_focus(Some(-1), false),
            "pagedown" => side.move_focus(Some(10), false),
            "pageup" => side.move_focus(Some(-10), false),
            "home" => side.move_focus(None, false),
            // Explorer: Right expands the highlighted folder, Left collapses it.
            "right" | "left" => {
                let open = e.keystroke.key == "right";
                if let Some(row) = side.focused_row().cloned()
                    && (!open || self.expandable(&row))
                {
                    self.expand_side_row(row.section, &row.path, row.plugin.is_some(), open, cx);
                }
            }
            "end" => side.move_focus(None, true),
            "enter" | "space" => {
                if let Some(row) = side.focused_row().filter(|r| !r.plugin.as_ref().is_some_and(|e| e.inert())) {
                    let path = row.path.clone();
                    let action = if row.file { SideAction::OpenFile(path) } else { SideAction::Go(path) };
                    self.side_action(action, window, cx);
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

/// The system's folder icon (painted in `color`) from the icon cache at the window's scale; `None` while it is
/// being made (the window is drawn again when it is ready) or when the system has none.
pub(super) fn cached_folder_icon(
    color: Option<filemar_core::folder_colors::Rgb>,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<crate::icons::Icon> {
    crate::icons::Icons::ensure(cx);
    let px = (m::ICON_SMALL * window.scale_factor()).round() as u32;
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

/// The icon of a favorite file (its type's icon) from the icon cache; `None` while it is being made.
pub(super) fn cached_file_icon(
    path: &std::path::Path,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<crate::icons::Icon> {
    crate::icons::Icons::ensure(cx);
    let px = (m::ICON_SMALL * window.scale_factor()).round() as u32;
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

/// The frame of a section header.
fn header_frame(index: usize, p: &Palette) -> gpui::Stateful<gpui::Div> {
    let hover = p.text;
    div()
        .id(("side_header", index))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(m::SIDEBAR_ROW_HEIGHT - 4.0))
        .pl(px(8.0))
        .mt(px(if index == 0 { 0.0 } else { 6.0 }))
        .text_size(px(m::FONT_SMALL))
        .text_color(p.text_secondary)
        .hover(move |s| s.text_color(hover))
}

/// A dot in a plugin entry's color, in place of an icon.
fn color_dot(color: gpui::Rgba) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(m::ICON_SMALL))
        .child(div().size(px(10.0)).rounded_full().bg(color))
}

/// A small red cross at the icon's corner (an unreachable network location, like Explorer's disconnected drives).
fn unreachable_mark() -> impl IntoElement {
    let red = gpui::rgb(0xC42B1C);
    div().absolute().right(px(-2.5)).bottom(px(-2.5)).size(px(9.0)).rounded_full().bg(red).child(
        crate::widgets::pen::icon(9.0, gpui::white(), |p| {
            p.width = 1.2;
            p.line((-2.0, -2.0), (2.0, 2.0));
            p.line((-2.0, 2.0), (2.0, -2.0));
        }),
    )
}
