//! What a shelf view needs from its window, and the two ways a window shows it.

use crate::commands::Cmd;
use filemar_fs::path::Place;
use gpui::{App, EntityId, Window};
use std::ffi::OsString;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Flyout,
    Panel,
}

/// The window a shelf view is in, as the view needs it: running a command, showing an item in its folder, the folder
/// the shelf's actions would go to. The window makes it with its own handle.
pub(crate) trait ShelfWindow {
    /// The window's view (an icon that is not ready yet draws it again when it is).
    fn id(&self) -> EntityId;
    fn command(&self, cmd: Cmd, window: &mut Window, cx: &mut App);
    /// Shows `folder` (with item `name` selected).
    fn reveal(&self, folder: Place, name: Option<OsString>, window: &mut Window, cx: &mut App);
    /// Where the shelf's items would go (the folder shown in the window), if they can go there.
    fn target(&self, cx: &App) -> Option<Place>;
}
