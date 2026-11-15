//! A plugin's surface in one window (API 0.9, `abi::surface`): the children of a node as a list or a tree
//! ([`nodes`]), docked controls with a text editor and buttons ([`widgets`]), or a canvas the plugin draws
//! ([`canvas`]). One entity per surface and window;
//! the window places it – as a view of the list area, a page of the preview pane or a pane of the navigation pane
//! (`app/surfaces.rs`) – and carries out what it asks for ([`SurfaceEvent`]).

mod bench;
mod canvas;
mod nodes;
mod widgets;

use crate::plugins::surfaces::Def;
use crate::shared::Shared;
use crate::theme;
use filemar_plugin_api::abi::SURFACE_VIEW;
use filemar_plugin_host::client::{Event, SurfaceContent};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Point, Render, Styled as _, Window, div,
};
use std::path::PathBuf;
use std::sync::Arc;

/// What a surface asks its window to do.
#[derive(Clone, Debug)]
pub enum SurfaceEvent {
    /// Open a node of the type `node_type`: a container shows in the list, a node of a file's role opens with a
    /// program, any other node is activated where its type allows it.
    Open { path: PathBuf, node_type: String, container: bool },
    /// Show a container in a new tab.
    OpenInNewTab(PathBuf),
    /// The context menu of the selected nodes (path, node type) at `at`.
    Menu { nodes: Vec<(String, String)>, at: Point<Pixels> },
    /// Open the target of a canvas's item as the list opens it: a node or a real file or folder.
    OpenTarget(PathBuf),
    /// The context menu of the targets of a canvas's selected items at `at`.
    TargetMenu { targets: Vec<PathBuf>, at: Point<Pixels> },
}

enum Body {
    Nodes(nodes::NodePane),
    Widgets(widgets::WidgetPane),
    Canvas(canvas::CanvasPane),
}

pub struct SurfaceView {
    pub def: Arc<Def>,
    /// The id of the window it is shown in (its events name it).
    window: String,
    focus: FocusHandle,
    body: Body,
}

impl EventEmitter<SurfaceEvent> for SurfaceView {}

impl Focusable for SurfaceView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SurfaceView {
    pub fn new(def: Arc<Def>, window_id: String, window: &mut Window, cx: &mut Context<Self>) -> SurfaceView {
        let focus = cx.focus_handle();
        let body = match &def.surface.content {
            SurfaceContent::Nodes { node, profile, tree } => {
                Body::Nodes(nodes::NodePane::new(def.key.clone(), node.clone(), profile.clone(), *tree))
            }
            SurfaceContent::Widgets(controls) => {
                Body::Widgets(widgets::WidgetPane::new(def.key.clone(), controls, window, cx))
            }
            SurfaceContent::Canvas { hover } => Body::Canvas(canvas::CanvasPane::new(*hover)),
        };
        SurfaceView { def, window: window_id, focus, body }
    }

    /// Shown as a view of the list area (with columns), else in a pane.
    fn in_view(&self) -> bool {
        self.def.surface.place == SURFACE_VIEW
    }

    /// Hands the plugin an event about this surface.
    fn tell(&self, event: Event, cx: &App) {
        Shared::get(cx).plugins.send_event(&self.def.key.plugin, event);
    }

    /// The keyboard focus goes into the surface: its first text field, else the surface itself.
    pub fn focus_in(&self, window: &mut Window, cx: &mut App) {
        let first = match &self.body {
            Body::Widgets(w) => w.first_focus(cx),
            Body::Nodes(_) | Body::Canvas(_) => None,
        };
        window.focus(&first.unwrap_or_else(|| self.focus.clone()), cx);
    }
}

impl Render for SurfaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(Shared::get(cx).settings.theme, window);
        let content = match self.body {
            Body::Nodes(_) => self.render_nodes(p, window, cx),
            Body::Widgets(_) => self.render_widgets(p, window, cx),
            Body::Canvas(_) => self.render_canvas(window, cx),
        };
        div()
            .id("surface")
            .track_focus(&self.focus)
            .key_context("Surface")
            // Keys reach the focused element and what lies around it, so the nodes' keys are taken here.
            .on_key_down(cx.listener(|this, e, window, cx| match this.body {
                Body::Nodes(_) => this.nodes_key(e, window, cx),
                Body::Canvas(_) => this.canvas_key(e, cx),
                Body::Widgets(_) => {}
            }))
            .on_key_up(cx.listener(|this, e, _, cx| {
                if matches!(this.body, Body::Canvas(_)) {
                    this.canvas_key_up(e, cx);
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(p.content)
            .text_color(p.text)
            .child(content)
    }
}
