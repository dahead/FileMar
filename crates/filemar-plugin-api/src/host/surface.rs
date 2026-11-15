//! Surfaces in the Rust SDK (API 0.9, [`crate::abi::surface`]): what the plugin shows itself – a view of the list
//! area, a page of the preview pane or a pane of the navigation pane, holding its nodes or docked controls – and
//! the calls that keep a widget surface's controls up to date.

use super::form::RawControls;
use super::{Error, Host, check};
use crate::Address;
use crate::abi::{self, FmCanvasContent, FmNodeContent, FmStr, FmSurface, FmWidgetContent};
use crate::host::Control;
use std::ffi::c_void;

/// Where a surface is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfacePlace {
    /// A view of the list area, offered in the View menu, the command palette and per tab.
    #[default]
    View,
    /// A page of the preview pane.
    PreviewPane,
    /// A pane at the bottom of the navigation pane.
    NavigationPane,
}

/// How a node surface shows the children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NodeLayout {
    #[default]
    List,
    /// Nodes with [`crate::Node::has_children`] expand into their own children.
    Tree,
}

/// The nodes a surface shows: the children of `node`, asked for with [`crate::Place::Pane`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeSurface<'a> {
    pub node: Address,
    /// Id of one of the plugin's profiles: its fields are the columns (in the list area) and the order of the
    /// nodes' values; empty: the root's.
    pub profile: &'a str,
    pub layout: NodeLayout,
}

/// A canvas the plugin draws ([`crate::canvas`], [`Host::canvas_present`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanvasSurface {
    /// The pointer's moves come while no button is held too ([`crate::Event::CanvasPointerMove`]).
    pub hover: bool,
}

/// What a surface holds.
#[derive(Clone, Debug)]
pub enum SurfaceContent<'a> {
    /// The children of a node, as a list or a tree.
    Nodes(NodeSurface<'a>),
    /// Controls, top to bottom: those of a dialog, plus [`crate::ControlKind::Editor`] and
    /// [`crate::ControlKind::Button`]. Every control with a value is live.
    Widgets(&'a [Control<'a>]),
    /// A canvas the plugin draws.
    Canvas(CanvasSurface),
}

/// Around which lists a surface shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceTargets {
    /// Lists of real folders.
    pub folders: bool,
    /// The levels of the plugin's roots whose profile names the surface ([`crate::Profile::surfaces`]).
    pub roots: bool,
}

/// Something the plugin shows itself ([`Host::register_surface`]); see [`crate::abi::FmSurface`].
#[derive(Clone, Debug)]
pub struct Surface<'a> {
    pub id: &'a str,
    /// Its name: the View menu's entry, the preview pane's page, the pane's header.
    pub title: &'a str,
    /// Id of one of the plugin's icons; empty: none.
    pub icon: &'a str,
    pub place: SurfacePlace,
    pub content: SurfaceContent<'a>,
    pub targets: SurfaceTargets,
}

impl Host {
    /// Registers a surface; registering its id again replaces it. Where it is shown the plugin hears with
    /// [`crate::Event::SurfaceShown`] and [`crate::Event::SurfaceHidden`].
    pub fn register_surface(&self, surface: &Surface<'_>) -> Result<(), Error> {
        let place = match surface.place {
            SurfacePlace::View => abi::SURFACE_VIEW,
            SurfacePlace::PreviewPane => abi::SURFACE_PREVIEW_PANE,
            SurfacePlace::NavigationPane => abi::SURFACE_NAVIGATION_PANE,
        };
        let targets = if surface.targets.folders { abi::SURFACE_FOLDERS } else { 0 }
            | if surface.targets.roots { abi::SURFACE_ROOTS } else { 0 };
        let raw = |content: u32, details: *const c_void| FmSurface {
            size: size_of::<FmSurface>(),
            id: FmStr::new(surface.id),
            title: FmStr::new(surface.title),
            icon: FmStr::new(surface.icon),
            place,
            content,
            details,
            targets,
        };
        match &surface.content {
            SurfaceContent::Nodes(nodes) => nodes.node.with_abi(|node| {
                let details = FmNodeContent {
                    size: size_of::<FmNodeContent>(),
                    node: *node,
                    profile: FmStr::new(nodes.profile),
                    layout: match nodes.layout {
                        NodeLayout::List => abi::NODES_LIST,
                        NodeLayout::Tree => abi::NODES_TREE,
                    },
                };
                let raw = raw(abi::SURFACE_NODES, (&raw const details).cast());
                // SAFETY: valid table; the surface, its details and every string they point to live for the call.
                check(unsafe { (self.api.register_surface)(self.api.host, &raw) })
            }),
            SurfaceContent::Widgets(controls) => {
                let controls = RawControls::new(controls);
                let details = FmWidgetContent {
                    size: size_of::<FmWidgetContent>(),
                    controls: controls.controls.as_ptr(),
                    control_count: controls.controls.len(),
                };
                let raw = raw(abi::SURFACE_WIDGETS, (&raw const details).cast());
                // SAFETY: valid table; the surface, the controls with their details and the strings live for the
                // call.
                check(unsafe { (self.api.register_surface)(self.api.host, &raw) })
            }
            SurfaceContent::Canvas(canvas) => {
                let details = FmCanvasContent {
                    size: size_of::<FmCanvasContent>(),
                    flags: if canvas.hover { abi::CANVAS_HOVER } else { 0 },
                };
                let raw = raw(abi::SURFACE_CANVAS, (&raw const details).cast());
                // SAFETY: valid table; the surface, its details and the strings live for the call.
                check(unsafe { (self.api.register_surface)(self.api.host, &raw) })
            }
        }
    }

    /// Sets the value of the control `control` of the widget surface `surface` in every window (no
    /// [`crate::Event::SurfaceChanged`] follows).
    pub fn surface_set_value(&self, surface: &str, control: &str, value: &str) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe {
            (self.api.surface_set_value)(self.api.host, FmStr::new(surface), FmStr::new(control), FmStr::new(value))
        })
    }

    /// Turns a control of a widget surface on or off (shown but not changeable).
    pub fn surface_set_enabled(&self, surface: &str, control: &str, enabled: bool) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe {
            (self.api.surface_set_enabled)(self.api.host, FmStr::new(surface), FmStr::new(control), u32::from(enabled))
        })
    }

    /// Shows `text` below a control of a widget surface as its error (empty: clears it); the surface's buttons are
    /// off while a control has an error.
    pub fn surface_set_error(&self, surface: &str, control: &str, text: &str) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe {
            (self.api.surface_set_error)(self.api.host, FmStr::new(surface), FmStr::new(control), FmStr::new(text))
        })
    }
}
