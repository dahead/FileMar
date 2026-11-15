//! Surfaces (API 0.9): what a plugin shows itself, registered once ([`super::FmHostApi::register_surface`]) with
//! where it is shown, what it holds and around which lists.
//!
//! - **Where** ([`FmSurface::place`]): a view of the list area ([`SURFACE_VIEW`]) – picked in the View menu, the
//!   command palette and per tab, with the tabs, the address bar and the navigation pane around it –, a page of
//!   the preview pane ([`SURFACE_PREVIEW_PANE`]) or a pane at the bottom of the navigation pane
//!   ([`SURFACE_NAVIGATION_PANE`]).
//! - **What** ([`FmSurface::content`]): nodes of the plugin ([`SURFACE_NODES`], [`FmNodeContent`]) – the children
//!   of a node, as a list or a tree, with selection, activation, context menu and changes as in the list – or
//!   widgets ([`SURFACE_WIDGETS`], [`FmWidgetContent`]): the controls of a dialog ([`super::FmControl`]) docked,
//!   plus a text editor ([`super::CONTROL_EDITOR`]) and buttons ([`super::CONTROL_BUTTON`]) – or a canvas the
//!   plugin draws itself ([`SURFACE_CANVAS`], [`super::FmCanvasContent`], [`super::canvas`]).
//! - **Around which lists** ([`FmSurface::targets`]): lists of real folders ([`SURFACE_FOLDERS`]) and the levels
//!   of the plugin's own roots whose profile names the surface ([`SURFACE_ROOTS`], [`super::FmProfile::surfaces`]).
//!   In those levels the profile decides the views: the plugin's views it names, and filemar's built-in views
//!   only where its commands name them (`"View(Details)"`, …); a level whose profile names no built-in view shows
//!   the first view it names. In real folders a plugin's views come in addition to filemar's.
//!
//! A surface shows the same in every window. The plugin hears where it is shown: [`EVENT_SURFACE_SHOWN`] when it
//! starts showing in a window and when the list it accompanies there shows another folder (a pane of the
//! navigation pane only while it is open, a page of the preview pane only while it is picked),
//! [`EVENT_SURFACE_HIDDEN`] when no window shows it any more. Widgets are live in both directions: the
//! plugin sets values, states and errors at any time (`surface_set_value`, `surface_set_enabled`,
//! `surface_set_error`), the user's changes come as [`EVENT_SURFACE_CHANGED`] (after a pause in typing; a check
//! box or a drop-down at once) and a button as [`EVENT_SURFACE_BUTTON`] with the values of every control. A button
//! is off while a control is wrong (a required one empty, a number out of its range, the plugin's error). The
//! selection of nodes comes as [`EVENT_SURFACE_SELECTION`].
//!
//! Registering an id again replaces the surface: what shows it follows (the values of its controls start anew).

use super::{FmAddress, FmControl, FmStr, FmStrList};
use std::ffi::c_void;

/// [`FmSurface::place`]: a view of the list area, offered next to filemar's views.
pub const SURFACE_VIEW: u32 = 1;
/// A page of the preview pane: while the surface applies, the pane shows a row of pages – filemar's preview and
/// the surfaces – and remembers the one picked last.
pub const SURFACE_PREVIEW_PANE: u32 = 2;
/// A pane at the bottom of the navigation pane, below its sections, with the surface's title as its header (a
/// click collapses it).
pub const SURFACE_NAVIGATION_PANE: u32 = 3;

/// [`FmSurface::content`]: the children of a node; [`FmSurface::details`] is an [`FmNodeContent`].
pub const SURFACE_NODES: u32 = 1;
/// Controls; [`FmSurface::details`] is an [`FmWidgetContent`].
pub const SURFACE_WIDGETS: u32 = 2;
/// A canvas the plugin draws ([`super::canvas`]); [`FmSurface::details`] is an [`super::FmCanvasContent`].
pub const SURFACE_CANVAS: u32 = 3;

/// [`FmSurface::targets`]: shown around lists of real folders (also search results and archives).
pub const SURFACE_FOLDERS: u32 = 1 << 0;
/// Shown in the levels of the plugin's roots whose profile names it ([`super::FmProfile::surfaces`]).
pub const SURFACE_ROOTS: u32 = 1 << 1;
/// All targets this API version knows.
pub const SURFACE_TARGETS_ALL: u32 = SURFACE_FOLDERS | SURFACE_ROOTS;

/// Most controls of a widget surface.
pub const SURFACE_CONTROLS_MAX: usize = 200;

/// Something the plugin shows itself ([`super::FmHostApi::register_surface`]); see the module docs.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSurface {
    pub size: usize,
    pub id: FmStr,
    /// Its name, in filemar's language: the View menu's entry, the preview pane's page, the pane's header.
    pub title: FmStr,
    /// Id of a registered icon ([`super::FmIcon`]) next to the title; empty: none.
    pub icon: FmStr,
    /// `SURFACE_VIEW`, `SURFACE_PREVIEW_PANE` or `SURFACE_NAVIGATION_PANE`.
    pub place: u32,
    /// `SURFACE_NODES`, `SURFACE_WIDGETS` or `SURFACE_CANVAS`.
    pub content: u32,
    /// What the content needs: an [`FmNodeContent`], an [`FmWidgetContent`] or an [`super::FmCanvasContent`],
    /// borrowed for the call.
    pub details: *const c_void,
    /// `SURFACE_FOLDERS` and / or `SURFACE_ROOTS`; not 0.
    pub targets: u32,
}

/// [`FmNodeContent::layout`]: the children as a list.
pub const NODES_LIST: u32 = 0;
/// As a tree: a node with [`super::NODE_HAS_CHILDREN`] expands into its own children, asked for the same way.
pub const NODES_TREE: u32 = 1;

/// [`FmSurface::details`] of [`SURFACE_NODES`]: whose children the surface shows. filemar asks for them with
/// [`super::FmPluginApi::children`] and [`super::PLACE_PANE`]; [`super::FmHostApi::nodes_changed`] for the node
/// (or one expanded in the tree) updates the surface. A click selects as in the list; a double click or Enter
/// shows a container in the list, opens a node of a file's role with a program and activates any other node its
/// type allows to ([`super::CAN_ACTIVATE`]); the context menu holds the plugin's entries for nodes
/// ([`super::FmNodeMenuItem`]), Open and Properties.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNodeContent {
    pub size: usize,
    /// The node whose children the surface shows: a root of the plugin, or any node below it.
    pub node: FmAddress,
    /// Id of a registered profile: its fields are the columns after the label (in the list area; the panes show
    /// the labels only), and the values of the shown nodes follow them. Empty: the root's profile.
    pub profile: FmStr,
    /// `NODES_LIST` or `NODES_TREE`.
    pub layout: u32,
}

/// [`FmSurface::details`] of [`SURFACE_WIDGETS`]: the controls, top to bottom. Every kind of a dialog's controls,
/// plus [`super::CONTROL_EDITOR`] and [`super::CONTROL_BUTTON`]; every control with a value is live
/// ([`super::CONTROL_LIVE`] is not needed).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmWidgetContent {
    pub size: usize,
    /// `control_count` elements walked by their `size`, at most [`SURFACE_CONTROLS_MAX`].
    pub controls: *const FmControl,
    pub control_count: usize,
}

/// [`super::EVENT_SURFACE_SHOWN`]: the surface shows in a window, next to the list that shows `folder` – sent when
/// it starts showing there and when that list shows another folder.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSurfaceShownEvent {
    pub size: usize,
    /// The surface's id.
    pub surface: FmStr,
    /// Id of the window ([`super::FmWindowInfo::id`]).
    pub window: FmStr,
    /// What the window's active list shows: a folder's full path or the path of a container of nodes.
    pub folder: FmStr,
}

/// [`super::EVENT_SURFACE_HIDDEN`]: no window shows the surface any more.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSurfaceHiddenEvent {
    pub size: usize,
    pub surface: FmStr,
}

/// [`super::EVENT_SURFACE_CHANGED`]: the user changed a control of a widget surface.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSurfaceChangedEvent {
    pub size: usize,
    pub surface: FmStr,
    /// The window it was changed in.
    pub window: FmStr,
    /// The control's id and its new value.
    pub control: FmStr,
    pub value: FmStr,
}

/// [`super::EVENT_SURFACE_BUTTON`]: the user pressed a button ([`super::CONTROL_BUTTON`]) of a widget surface.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSurfaceButtonEvent {
    pub size: usize,
    pub surface: FmStr,
    /// The window it was pressed in: where a result belongs (`navigate` with that window's list).
    pub window: FmStr,
    /// The button's id.
    pub button: FmStr,
    /// The ids of the surface's controls that have a value, and their values (`values[i]` belongs to `ids[i]`).
    pub ids: FmStrList,
    pub values: FmStrList,
}

/// [`super::EVENT_SURFACE_SELECTION`]: the selection of a node surface, or of the items of a canvas that have a
/// target ([`super::FmCanvasHit::target`]), changed.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSurfaceSelectionEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    /// The paths of the selected nodes ([`super::FmHostApi::node_path`]); of a canvas the targets of its selected
    /// items.
    pub paths: FmStrList,
    /// The focused node's path (of a canvas the target clicked last); empty: none.
    pub focused: FmStr,
}
