//! A node surface (API 0.9, `abi::FmNodeContent`): the children of the plugin's node as a list, or as a tree whose
//! nodes with children expand. A click selects (Ctrl adds or removes, Shift a range), a double click or Enter opens
//! the node, a middle click shows a container in a new tab, the context menu is the window's; the arrow keys move,
//! ←/→ collapse and expand. In the list area the fields of the surface's profile follow the label as columns. The
//! plugin hears the selection once it rests.

use super::{SurfaceEvent, SurfaceView};
use crate::glyphs::{self, Glyph};
use crate::plugins::surfaces::Key;
use crate::plugins::surfaces::nodes::{self, Children, PaneNode};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use filemar_core::i18n::t;
use filemar_plugin_host::client::Event;
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window, div,
    prelude::FluentBuilder as _, px, uniform_list,
};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// A changed selection is told to the plugin once it rests this long.
const SELECTION_REST: Duration = Duration::from_millis(250);
/// How deep a tree is shown.
const MAX_DEPTH: u8 = 32;

/// One shown row: a node of a list of children, and how deep it lies.
struct Row {
    nodes: Arc<[PaneNode]>,
    index: usize,
    depth: u8,
}

impl Row {
    fn node(&self) -> &PaneNode {
        &self.nodes[self.index]
    }
}

pub(super) struct NodePane {
    key: Key,
    /// The node whose children are shown, and the profile of their values.
    node: String,
    profile: String,
    tree: bool,
    /// The paths of the nodes expanded in the tree.
    expanded: Vec<String>,
    /// The paths of the selected nodes, and the focused one.
    selected: Vec<String>,
    focused: Option<String>,
    /// The row a Shift+click extends from.
    anchor: Option<usize>,
    /// The rows of the last render.
    rows: Vec<Row>,
    scroll: UniformListScrollHandle,
    /// Counts the selection's changes; a change is told when no newer one came during the rest.
    changes: u64,
}

impl NodePane {
    pub(super) fn new(key: Key, node: String, profile: String, tree: bool) -> NodePane {
        NodePane {
            key,
            node,
            profile,
            tree,
            expanded: Vec::new(),
            selected: Vec::new(),
            focused: None,
            anchor: None,
            rows: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            changes: 0,
        }
    }

    /// Builds the rows from what is known now (asking for what is not); the message to show instead, if any.
    fn build_rows(&mut self) -> Option<String> {
        self.rows.clear();
        match nodes::children(&self.key, &self.node, &self.profile) {
            Children::Loading => Some(t("Loading …").to_owned()),
            Children::Message(text) => Some(text),
            Children::Nodes(list) if list.is_empty() => Some(t("This is empty.").to_owned()),
            Children::Nodes(list) => {
                self.push_rows(list, 0);
                None
            }
        }
    }

    fn push_rows(&mut self, list: Arc<[PaneNode]>, depth: u8) {
        for index in 0..list.len() {
            let node = &list[index];
            let open = self.tree && node.has_children && depth < MAX_DEPTH && self.expanded.contains(&node.path);
            let below = open.then(|| nodes::children(&self.key, &node.path, &self.profile));
            self.rows.push(Row { nodes: list.clone(), index, depth });
            if let Some(Children::Nodes(children)) = below {
                self.push_rows(children, depth + 1);
            }
        }
    }

    fn row_of(&self, path: &str) -> Option<usize> {
        self.rows.iter().position(|r| r.node().path == path)
    }

    fn select_only(&mut self, row: usize) {
        let path = self.rows[row].node().path.clone();
        self.selected = vec![path.clone()];
        self.focused = Some(path);
        self.anchor = Some(row);
    }

    /// A click on `row` with the modifiers of `e`: alone, added or removed (Ctrl), a range (Shift).
    fn click(&mut self, row: usize, ctrl: bool, shift: bool) {
        let path = self.rows[row].node().path.clone();
        match (ctrl, shift, self.anchor) {
            (_, true, Some(anchor)) => {
                let range = anchor.min(row)..=anchor.max(row);
                self.selected = self.rows[range].iter().map(|r| r.node().path.clone()).collect();
                self.focused = Some(path);
            }
            (true, _, _) => {
                match self.selected.iter().position(|p| *p == path) {
                    Some(at) => drop(self.selected.remove(at)),
                    None => self.selected.push(path.clone()),
                }
                self.focused = Some(path);
                self.anchor = Some(row);
            }
            _ => self.select_only(row),
        }
    }

    /// Expands or collapses the node of `row`; collapsing drops what was read below it.
    fn set_expanded(&mut self, row: usize, open: bool) {
        let node = self.rows[row].node();
        if !self.tree || !node.has_children {
            return;
        }
        let path = node.path.clone();
        let known = self.expanded.iter().position(|p| *p == path);
        match (open, known) {
            (true, None) => self.expanded.push(path),
            (false, Some(at)) => {
                self.expanded.remove(at);
                // Expanded nodes below it close too.
                let below: Vec<String> =
                    self.expanded.iter().filter(|p| filemar_core::chain::rest(&path, p).is_some()).cloned().collect();
                self.expanded.retain(|p| !below.contains(p));
                for gone in below.iter().chain(std::iter::once(&path)) {
                    nodes::collapse(&self.key, gone);
                }
            }
            _ => {}
        }
    }

    /// The selected nodes as (path, node type), in the order of the rows.
    fn selection(&self) -> Vec<(String, String)> {
        let rows = self.rows.iter().map(Row::node).filter(|n| self.selected.contains(&n.path));
        rows.map(|n| (n.path.clone(), n.node_type.clone())).collect()
    }
}

impl NodePane {
    pub(super) fn bench_rows(&self) -> Vec<String> {
        self.rows.iter().map(|r| format!("{}{}", "  ".repeat(usize::from(r.depth)), r.node().label)).collect()
    }

    pub(super) fn bench_select(&mut self, row: usize) {
        self.select_only(row);
    }
}

impl SurfaceView {
    pub(super) fn pane(&mut self) -> &mut NodePane {
        match &mut self.body {
            super::Body::Nodes(pane) => pane,
            super::Body::Widgets(_) => unreachable!("only a node surface has a node pane"),
        }
    }

    /// The selection changed: the plugin hears it once it rests.
    pub(super) fn selection_changed(&mut self, cx: &mut Context<Self>) {
        let pane = self.pane();
        pane.changes += 1;
        let changes = pane.changes;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SELECTION_REST).await;
            let _ = this.update(cx, |this, cx| {
                let pane = this.pane();
                if pane.changes != changes {
                    return;
                }
                let paths = pane.selection().into_iter().map(|(path, _)| path).collect();
                let focused = pane.focused.clone().unwrap_or_default();
                let event = Event::SurfaceSelection {
                    surface: this.def.key.id.clone(),
                    window: this.window.clone(),
                    paths,
                    focused,
                };
                this.tell(event, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn open_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let node = self.pane().rows[row].node();
        let (path, node_type, container) = (PathBuf::from(&node.path), node.node_type.clone(), node.container);
        cx.emit(SurfaceEvent::Open { path, node_type, container });
    }

    fn row_down(&mut self, row: usize, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let pane = self.pane();
        if row >= pane.rows.len() {
            return;
        }
        let m = e.modifiers;
        pane.click(row, m.control || m.platform, m.shift);
        self.selection_changed(cx);
    }

    fn row_click(&mut self, row: usize, e: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.click_count() >= 2 && row < self.pane().rows.len() {
            self.open_row(row, cx);
        }
    }

    fn row_menu(&mut self, row: usize, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let pane = self.pane();
        if row >= pane.rows.len() {
            return;
        }
        if !pane.selected.contains(&pane.rows[row].node().path) {
            pane.select_only(row);
            self.selection_changed(cx);
        }
        let nodes = self.pane().selection();
        cx.emit(SurfaceEvent::Menu { nodes, at: e.position });
    }

    pub(super) fn toggle_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let pane = self.pane();
        let open = !pane.expanded.contains(&pane.rows[row].node().path);
        pane.set_expanded(row, open);
        cx.notify();
    }

    pub(super) fn nodes_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let pane = self.pane();
        let last = pane.rows.len().checked_sub(1);
        let at = pane.focused.as_deref().and_then(|f| pane.row_of(f));
        let target = match (e.keystroke.key.as_str(), at, last) {
            (_, _, None) => return,
            ("down", Some(at), Some(last)) => (at + 1).min(last),
            ("up", Some(at), _) => at.saturating_sub(1),
            ("down" | "up" | "home", None, _) | ("home", _, _) => 0,
            ("end", _, Some(last)) => last,
            ("enter", Some(at), _) => {
                cx.stop_propagation();
                return self.open_row(at, cx);
            }
            ("right" | "left", Some(at), _) => {
                pane.set_expanded(at, e.keystroke.key == "right");
                cx.stop_propagation();
                return cx.notify();
            }
            _ => return,
        };
        cx.stop_propagation();
        let pane = self.pane();
        if m.shift && pane.anchor.is_some() {
            pane.click(target, false, true);
        } else {
            pane.select_only(target);
        }
        pane.scroll.scroll_to_item(target, gpui::ScrollStrategy::Top);
        self.selection_changed(cx);
    }

    pub(super) fn render_nodes(&mut self, p: &'static Palette, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let in_view = self.in_view();
        let plugin = self.def.key.plugin.clone();
        let pane = self.pane();
        if let Some(text) = pane.build_rows() {
            let message = div().p(px(12.0)).text_color(p.text_secondary).text_size(px(m::FONT_SMALL)).child(text);
            return message.into_any_element();
        }
        // The columns: the profile's fields, in the list area only.
        let columns: Vec<String> = match in_view {
            true => crate::plugins::vfs::profiles::of_level_named(std::path::Path::new(&pane.node), &pane.profile)
                .map(|profile| {
                    let title = |id: &String| crate::plugins::vfs::types::field(&plugin, id).map(|(_, t)| t);
                    profile.fields.iter().map(|id| title(id).unwrap_or_default()).collect()
                })
                .unwrap_or_default(),
            false => Vec::new(),
        };
        let (count, scroll) = (pane.rows.len(), pane.scroll.clone());
        let header = (!columns.is_empty()).then(|| {
            let cell = |text: String| {
                div()
                    .flex_none()
                    .w(px(m::SURFACE_COLUMN_WIDTH))
                    .px(px(8.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(text)
            };
            div()
                .flex()
                .flex_none()
                .h(px(m::LIST_HEADER_HEIGHT))
                .items_center()
                .border_b_1()
                .border_color(p.divider)
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text_secondary)
                .child(div().flex_1().min_w_0().pl(px(12.0)).child(t("Name")))
                .children(columns.iter().cloned().map(cell))
        });
        let list = uniform_list(
            "surface_nodes",
            count,
            cx.processor(move |this, range: Range<usize>, window, cx| this.node_rows(range, in_view, p, window, cx)),
        )
        .track_scroll(&scroll)
        .flex_1()
        .min_h_0();
        div().flex().flex_col().size_full().min_h_0().children(header).child(list).into_any_element()
    }

    fn node_rows(
        &mut self,
        range: Range<usize>,
        in_view: bool,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let focused_surface = self.focus.is_focused(window);
        let plugin = self.def.key.plugin.clone();
        let scale = window.scale_factor();
        let pane = self.pane();
        let tree = pane.tree;
        let height = if in_view { m::LIST_ROW_HEIGHT } else { m::SIDEBAR_ROW_HEIGHT - 2.0 };
        let mut out = Vec::with_capacity(range.len());
        for row in range {
            let Some(r) = pane.rows.get(row) else { break };
            let node = r.node();
            let selected = pane.selected.contains(&node.path);
            let focused = focused_surface && pane.focused.as_deref() == Some(node.path.as_str());
            let open = pane.expanded.contains(&node.path);
            let type_icon = crate::plugins::vfs::types::get(&plugin, &node.node_type).map(|t| t.icon.clone());
            let icon = type_icon.filter(|id| !id.is_empty()).and_then(|id| {
                Shared::get(cx).plugins.view.icon(&plugin, &id).map(|set| set.at(m::ICON_SMALL, scale, p.dark))
            });
            let icon = match icon {
                Some(icon) => gpui::img(icon.image).size(px(m::ICON_SMALL)).into_any_element(),
                None if node.container => glyphs::folder(m::ICON_SMALL, glyphs::folder_color()).into_any_element(),
                None => div().size(px(m::ICON_SMALL)).into_any_element(),
            };
            let expander = div().id(("surface_expand", row)).flex_none().size(px(m::ICON_SMALL)).when(
                tree && node.has_children,
                |d| {
                    let glyph = if open { Glyph::Down } else { Glyph::Right };
                    d.cursor_pointer()
                        .child(glyphs::glyph(glyph, m::ICON_SMALL, p.text_secondary))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_row(row, cx)))
                },
            );
            let container = node.container.then(|| PathBuf::from(&node.path));
            let fill = selected.then(|| mix(p.content, p.accent, 0.18));
            let cells = node.values.iter().map(|value| {
                div()
                    .flex_none()
                    .w(px(m::SURFACE_COLUMN_WIDTH))
                    .px(px(8.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(p.text_secondary)
                    .child(value.clone())
            });
            let element = div()
                .id(("surface_node", row))
                .flex()
                .items_center()
                .gap(px(m::ICON_GAP - 2.0))
                .h(px(height))
                .mx(px(4.0))
                .pl(px(4.0 + f32::from(r.depth) * m::SIDEBAR_INDENT))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .when_some(fill, |d, f| d.bg(f))
                .when(!selected, |d| d.hover(|s| s.bg(mix(p.content, p.text, 0.08))))
                .when(focused, |d| d.border_1().border_color(p.accent))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e, window, cx| this.row_down(row, e, window, cx)),
                )
                .on_click(cx.listener(move |this, e, window, cx| this.row_click(row, e, window, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e, window, cx| this.row_menu(row, e, window, cx)),
                )
                .when_some(container, |d, path| {
                    d.on_mouse_up(
                        MouseButton::Middle,
                        cx.listener(move |_, _, _, cx| {
                            cx.emit(SurfaceEvent::OpenInNewTab(path.clone()));
                        }),
                    )
                })
                .when(tree, |d| d.child(expander))
                .child(div().flex_none().child(icon))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(node.label.clone()),
                )
                .when(in_view, |d| d.children(cells));
            out.push(element.into_any_element());
        }
        out
    }
}
