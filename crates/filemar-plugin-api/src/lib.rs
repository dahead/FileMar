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
mod event;
mod export;
mod host;
mod provide;

pub use event::{AppEvent, Event, FolderReason, OperationResult};
pub use export::{Invocation, Plugin};
pub use host::{
    Align, Button, Clipboard, Color, Column, Command, Dialog, DialogId, DriveKinds, Error, Events, FileOperation,
    FolderData, Host, Icon, Item, Level, ListInfo, LogLevel, Mark, MenuBarItem, MenuBarMenu, MenuItem, MenuTargets,
    NavTarget, OperationId, ProgressId, Provider, ProviderKind, Setting, SettingKind, SidebarEntry, SidebarSection,
    StatusItem, TabInfo, Theme, Toolbar, VirtualFolder, Which, WindowInfo,
};
pub use provide::{DocLine, Document, LineStyle, ProvideRequest, Provided, SpanStyle};

/// Implementation details of [`export_plugin!`]; not part of the API.
#[doc(hidden)]
pub mod __private {
    pub use crate::export::init;
}
