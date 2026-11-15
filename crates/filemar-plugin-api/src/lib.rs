//! filemar's plugin API.
//!
//! A filemar plugin is a native library (`.dll` on Windows, `.so` on Linux) with a C ABI, loaded by filemar's plugin
//! host process (`filemar-plugin-host`), never by filemar itself: a crashing plugin takes down the host, filemar
//! restarts it and disables the plugin. The library sits in its own folder below filemar's plugin folder, next to a
//! `plugin.toml` manifest (see `docs/plugins.md`).
//!
//! - [`abi`]: the raw C ABI, for plugins in any language.
//! - The rest of this crate: a safe Rust SDK. Implement [`Plugin`] and export it with [`export_plugin!`]:
//!
//! ```
//! use filemar_plugin_api::{Command, Host, Invocation, Plugin};
//!
//! struct Hello {
//!     host: Host,
//! }
//!
//! impl Plugin for Hello {
//!     fn load(host: Host) -> Result<Self, String> {
//!         host.register_command(&Command { id: "greet", title: "Say hello", ..Command::default() })
//!             .map_err(|e| e.to_string())?;
//!         Ok(Hello { host })
//!     }
//!
//!     fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
//!         self.host.info(&format!("hello from {}", invocation.folder()));
//!         Ok(())
//!     }
//! }
//!
//! filemar_plugin_api::export_plugin!(Hello);
//! ```

pub mod abi;
mod ask;
pub mod canvas;
mod canvas_event;
mod event;
mod export;
mod file;
pub mod files;
mod host;
mod level;
mod node;
mod node_ops;
mod provide;
mod request;

pub use canvas_event::{Buttons, Modifiers, PointerButton};
pub use event::{AppEvent, Event, FolderReason, JobResult, OperationResult};
pub use export::{Invocation, Plugin};
pub use file::{
    IconRequest, Image, Preview, PreviewRequest, PropertiesRequest, SaveRequest, TabContent, Text, ThumbnailRequest,
    ViewerRequest,
};
pub use host::{
    Align, ArchiveFormat, Attributes, Button, CanvasSurface, Clipboard, Color, Column, Command, CommandInfo, Conflict,
    Control, ControlKind, Dialog, DialogId, DialogState, DriveKinds, Error, Events, FavoriteKind, FileOperation,
    FileTypes, FolderData, Form, Host, Icon, Item, JobShow, Level, ListColumn, ListInfo, ListRef, LogLevel, Mark,
    MenuBarItem, MenuBarMenu, MenuItem, MenuPlace, MenuTargets, NavTarget, NodeLayout, NodeListInfo, NodeSurface,
    OperationId, OperationOptions, Pane, PreviewPlace, ProgressFlags, ProgressId, Provider, ProviderKind, Search,
    SearchScope, Select, SelectIn, SelectItems, SelectMode, SelectionInfo, Setting, SettingKind, SidebarEntry,
    SidebarSection, StatusItem, Surface, SurfaceContent, SurfacePlace, SurfaceTargets, TabAction, TabInfo, TabKind,
    TerminalPlace, Theme, Toolbar, TrashId, TrashItem, View, VirtualFolder, WindowAction, WindowInfo, wipe,
};
pub use level::{Menu, MenuEntry, Profile, Takeover};
pub use node::{Address, Description, Field, FieldKind, Node, NodeChanges, NodeType, Role, Root, Value};
pub use node_ops::{
    ActivateRequest, ActivateTarget, CreateRequest, DeleteRequest, RenameRequest, SearchRequest, TransferRequest,
};
pub use provide::{DocLine, Document, LineStyle, ProvideReason, ProvideRequest, Provided, SpanStyle};
pub use request::{
    Answer, Bytes, Children, ChildrenRequest, DescribeRequest, Place, ReadRequest, ResolveRequest, StatRequest,
    WriteFlags, WriteRequest,
};

/// Implementation details of [`export_plugin!`]; not part of the API.
#[doc(hidden)]
pub mod __private {
    pub use crate::export::init;
}
