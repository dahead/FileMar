//! The view interface by role (interface segregation): each role trait has defaults for a view that does not care;
//! [`ListView`] is their supertrait with a blanket impl, so a view implements the roles (an empty impl for one it
//! does not use) and is a `ListView`. Its mouse is [`ViewMouse`].

use super::item_targets::{ItemOp, OpUse, PickMenu, TargetSource, Targets};
use super::view_cmd::ViewCmd;
use super::view_cx::{ViewMut, ViewRead};
use super::view_link::ViewMsg;
use super::view_mouse::ViewMouse;
use filemar_core::settings::{ModeId, ViewId};
use filemar_core::zoom::{ZoomChange, ZoomLevel};
use filemar_fs::listing::{Applied, ItemIx, ItemKind, Row};
use filemar_fs::path::{Item, ItemPath, Place};
use filemar_ui_base::geom::{Rect, V2};
use gpui::{App, Bounds, ElementId, Hitbox, KeyDownEvent, Keystroke, Modifiers, Pixels, Point, SharedString, Window};
use std::hash::Hasher;
use std::rc::Rc;

/// What a view did with a key.
pub enum KeyUse {
    /// Taken: it goes no further.
    Used,
    /// Not taken, but the list's own keys stay off (the window's keymap may take it).
    Unused,
    /// Not taken: the list's own keys (navigation, type-ahead) come next.
    ListKeys,
}

/// What a drag over the list found.
pub struct DragOver {
    /// The folder a drop goes to; `None` refuses it.
    pub target: Option<Place>,
    /// The view's own drop highlight changed (the list's drop row is compared by the list).
    pub changed: bool,
}

/// An item of a file drag that a view takes in or gives out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraggedItem {
    pub path: ItemPath,
    pub kind: ItemKind,
}

/// Something in a view that takes dropped items itself, without copying or moving them into a folder.
pub trait DropTaker {
    /// What a drop does, for the badge at the pointer.
    fn label(&self) -> SharedString;

    fn take(&self, items: Vec<DraggedItem>, cx: &mut App);
}

/// What stands between the parts of a tooltip's line (a name, a size, a count).
pub const TIP_SEPARATOR: &str = "  ·  ";

/// A view's own tooltip: where it points (window coordinates), what it is for, and its text.
pub struct ViewTip {
    pub rect: Rect,
    pub id: TipId,
    pub text: SharedString,
}

/// What a view's tooltip is for: the view and the piece of it under the pointer (a number the view gives its
/// pieces), so the tip of another piece is another tip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TipId {
    view: ViewId,
    piece: u64,
}

impl TipId {
    pub fn new(view: ViewId, piece: u64) -> Self {
        Self { view, piece }
    }
}

/// The tooltip's element in the window.
impl From<TipId> for ElementId {
    fn from(id: TipId) -> Self {
        ElementId::NamedInteger(SharedString::from(format!("{}_tip", id.view.as_str())), id.piece)
    }
}

/// What [`ListView::advance`] leaves for the [`ListView::paint`] of the same frame.
#[derive(Clone, Copy)]
pub struct FrameInfo {
    /// The frame's time ([`filemar_ui_base::anim::now`]).
    pub now: f64,
    /// Another frame follows already (something moved or arrived while advancing).
    pub more: bool,
}

/// What happened to the list, told to every view that was made (the app's list broadcasts it).
pub enum ListChange<'a> {
    /// The shown place is left for this one (before the list changes).
    Leaving(&'a Place),
    /// Watcher changes were merged into the items (the removed ones still in the listing), before the shown order
    /// is rebuilt: a view still knows where the gone items stood.
    Applied(&'a Applied),
    /// File operations (or tagging, or another window) changed these folders: the views' scanned subfolders among
    /// them are read again (the watcher sees only the shown folder).
    FoldersChanged(&'a [ItemPath]),
    /// The list is on screen no more: its tab gave way to another one. It stays as it is and is shown again when
    /// the user comes back to its tab.
    Hidden,
}

/// A view's frame: the elements it lays out, what moves before the paint, and the paint.
pub trait ViewPaint {
    /// Lays out the elements the view shows in this frame (text fields on things in a drawn room), for a view that
    /// has some; [`Self::paint`] of the same frame paints them. They lie over the view: a press they take
    /// ([`gpui::InteractiveElement::occlude`]) does not reach the view's mouse.
    fn prepaint(&mut self, _vcx: &mut ViewMut<'_>, _bounds: Bounds<Pixels>, _window: &mut Window, _cx: &mut App) {}

    /// The first part of a frame, in a call of its own before [`Self::paint`]: what it asks the list to do (a door
    /// taken to another folder) has happened when the frame is painted. Returns what that paint gets.
    fn advance(
        &mut self,
        _vcx: &mut ViewMut<'_>,
        _bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> FrameInfo {
        FrameInfo { now: filemar_ui_base::anim::now(), more: false }
    }

    /// Paints a frame (`frame`: what [`Self::advance`] returned for it) and registers the view's mouse listeners.
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        frame: FrameInfo,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    );
}

/// A view's keys while it is shown.
pub trait ViewKeys {
    fn key_down(
        &mut self,
        _vcx: &mut ViewMut<'_>,
        _event: &KeyDownEvent,
        _window: &mut Window,
        _cx: &mut App,
    ) -> KeyUse {
        KeyUse::ListKeys
    }

    fn key_up(&mut self, _vcx: &mut ViewMut<'_>, _ks: &Keystroke, _cx: &mut App) {}

    fn modifiers(&mut self, _vcx: &mut ViewMut<'_>, _mods: Modifiers, _cx: &mut App) {}

    /// Type-ahead with the text typed so far; returns whether the view took it (else the list's rows are searched).
    fn type_ahead(&mut self, _vcx: &mut ViewMut<'_>, _prefix: &str, _skip_current: bool, _cx: &mut App) -> bool {
        false
    }
}

/// A file drag over the shown view.
pub trait ViewDrop {
    /// What at window point `p` takes the dragged items itself; asked first, also where the shown place takes no
    /// items. `None`: a drop goes to a folder ([`Self::drag_over`]).
    fn taker_at(&self, _vcx: &ViewRead<'_>, _p: V2, _cx: &App) -> Option<Rc<dyn DropTaker>> {
        None
    }

    /// A file drag is over window point `p` of a list that takes drops: the view marks its drop target.
    fn drag_over(&mut self, vcx: &mut ViewMut<'_>, p: V2, dragged: &[ItemPath], _cx: &mut App) -> DragOver {
        DragOver {
            target: vcx
                .grid_drop_target(p, dragged, |vcx, p| vcx.core.viewport().grid_hit(p, vcx.core.shown().view().len())),
            changed: false,
        }
    }

    /// Whether the view shows folders beside the shown place that may take a drop where the shown place takes none
    /// (the parent folders of an archive): [`Self::drag_over`] is then asked there too.
    fn drops_beside(&self) -> bool {
        false
    }

    /// The drag left or ended (or the list refuses drops): the view's drop highlight goes; returns whether it had one.
    fn drag_left(&mut self, _vcx: &mut ViewMut<'_>, _cx: &mut App) -> bool {
        false
    }
}

/// A view's own commands and its zoom.
pub trait ViewCommands {
    /// A zoom step, or back to the size the view starts with; returns whether this view owns zoom – then it never
    /// falls through to the icon sizes, also at its limit when nothing changed.
    fn zoom(&mut self, _vcx: &mut ViewMut<'_>, _change: ZoomChange, _cx: &mut App) -> bool {
        false
    }

    /// Whether that change of the zoom changes anything, for a view that owns zoom; `None` leaves it to the icon
    /// sizes.
    fn can_zoom(&self, _vcx: &ViewRead<'_>, _change: ZoomChange) -> Option<bool> {
        None
    }

    /// The zoom level of a view that owns zoom and zooms in fixed steps; `None` for one that has no level to name
    /// (it zooms smoothly or moves a camera) and for one that leaves zoom to the icon sizes.
    fn zoom_level(&self, _vcx: &ViewRead<'_>) -> Option<ZoomLevel> {
        None
    }

    /// Runs one of the view's own commands (menu bar, palette, context menu); returns whether `cmd` was one.
    fn command(&mut self, _vcx: &mut ViewMut<'_>, _cmd: ViewCmd, _cx: &mut App) -> bool {
        false
    }

    /// Whether one of the view's own commands can run now; `None`: `cmd` is not one of them.
    fn command_state(&self, _vcx: &ViewRead<'_>, _cmd: ViewCmd) -> Option<bool> {
        None
    }

    /// Whether one of the view's own toggles is on (a check mark); `None`: `cmd` is not one of them.
    fn checked(&self, _vcx: &ViewRead<'_>, _cmd: ViewCmd) -> Option<bool> {
        None
    }
}

/// What happens to a view besides input: switched to and from, the list changed, its worker's messages.
pub trait ViewLife {
    /// A message of the view's own worker, sent with the view's [`ViewId`]; the view downcasts it to its own type.
    fn receive(&mut self, _vcx: &mut ViewMut<'_>, _msg: ViewMsg, _cx: &mut App) {}

    /// Something happened to the list ([`ListChange`]); called for every view that was made, shown or not.
    fn on_change(&mut self, _vcx: &mut ViewMut<'_>, _change: &ListChange<'_>, _cx: &mut App) {}

    /// The settings are new to the view: called once when the view's state is made, after every change of the
    /// settings (shown or not) and when the user refreshes the list. The view reads what it needs of them here
    /// (`ViewHost::prefs`, its own section through `ViewHost::view_sections`) and keeps it, so painting derives
    /// nothing.
    fn settings_changed(&mut self, _vcx: &mut ViewMut<'_>, _cx: &mut App) {}

    /// The view was switched to from `from` (a mode of another view).
    fn enter(&mut self, _vcx: &mut ViewMut<'_>, _from: ModeId) {}

    /// The view was left: called once, at the first paint after that.
    fn leave(&mut self, _vcx: &mut ViewMut<'_>, _window: &mut Window) {}
}

/// What the window asks the shown view (status, tooltips, picks, the filter's count); these calls only read.
pub trait ViewQueries {
    /// The view's own part of the status bar.
    fn status(&self, _vcx: &ViewRead<'_>) -> Option<String> {
        None
    }

    /// The row under window point `p`.
    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<Row> {
        vcx.core.viewport().grid_row_at(p, vcx.core.shown().view().len())
    }

    /// Where a context menu opened with the keyboard appears (window coordinates).
    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        vcx.core.cursor_anchor()
    }

    /// Where what an item command would act on is drawn, as far as it is in view (window coordinates): it stays clear
    /// while a context menu veils the window. A view that shows a scene gives the whole scene.
    fn chosen_rects(&self, vcx: &ViewRead<'_>) -> Vec<Rect> {
        vcx.core.selected_rects()
    }

    /// Window position of the view's top left corner in the last paint.
    fn origin(&self, vcx: &ViewRead<'_>) -> V2 {
        vcx.core.viewport().grid_origin(vcx.core.mode())
    }

    /// The view's own tooltip, if one is to show.
    fn tip(&self, _vcx: &ViewRead<'_>) -> Option<ViewTip> {
        None
    }

    /// The tooltip of item `item` (a shortened name).
    fn item_tip(&self, vcx: &ViewRead<'_>, item: ItemIx) -> SharedString {
        SharedString::from(vcx.display_name(item).to_owned())
    }

    /// How many matches of the filter's text the view counts itself (a view that keeps every item and marks the
    /// matches in its own tree); `None`: the list's shown items are the matches.
    fn filter_matches(&self, _vcx: &ViewRead<'_>) -> Option<usize> {
        None
    }

    /// Feeds what [`Self::status`] depends on beyond the list's own state into the list's chrome stamp.
    fn hash_status(&self, _vcx: &ViewRead<'_>, _h: &mut dyn Hasher) {}
}

/// The view as a holder of items ([`Targets`]): what an item command acts on while it is shown, and the operations it
/// runs its own way.
pub trait ItemTargets {
    /// Whether the view picked things apart from the list's selection (scanned items, stations, deeper items).
    fn picks(&self) -> bool {
        false
    }

    /// What the view picked.
    fn picked(&self, _vcx: &ViewRead<'_>) -> Vec<Item> {
        Vec::new()
    }

    /// The place the picked items lie in, for the commands that need one: the shown place, unless the view picks
    /// from a folder of its own.
    fn picked_in(&self, vcx: &ViewRead<'_>) -> Option<Place> {
        vcx.core.place().cloned()
    }

    /// The context menu of what the view picked.
    fn pick_menu(&self) -> PickMenu {
        PickMenu::Places
    }

    /// The items a command acts on: the list's selection (with the deep selection), else what the view picked.
    fn targets(&self, vcx: &ViewRead<'_>) -> Targets {
        if vcx.core.has_selection() || !self.picks() {
            return vcx.selection_targets();
        }
        Targets { items: self.picked(vcx), folder: self.picked_in(vcx), source: TargetSource::View }
    }

    /// Runs `op` on `targets` the view's own way; [`OpUse::Unhandled`] leaves it to the window's operation.
    fn run_op(&mut self, _vcx: &mut ViewMut<'_>, _op: ItemOp, _targets: &Targets, _cx: &mut App) -> OpUse {
        OpUse::Unhandled
    }
}

/// Where the inline rename field over an item goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenameAt {
    /// Over the item's name in the list's rows (the classic views).
    Rows,
    /// Here, in window coordinates.
    At(Rect),
    /// Nowhere: the view does not show the item, so the rename ends.
    Hidden,
}

impl RenameAt {
    /// The field's place in a view that draws its items itself: `rect` if it shows the item.
    pub fn in_view(rect: Option<Rect>) -> Self {
        rect.map_or(RenameAt::Hidden, RenameAt::At)
    }
}

/// Where the inline rename field goes in the view.
pub trait ViewRename {
    /// Where the rename field over `item` (one of the shown items) goes.
    fn rename_at(&self, _vcx: &ViewRead<'_>, _item: ItemIx) -> RenameAt {
        RenameAt::Rows
    }

    /// Whether the one item the view picked apart from the list's selection can be renamed in the view.
    fn renames_pick(&self) -> bool {
        false
    }

    /// The picked item is about to be renamed: the view brings it into view.
    fn reveal_pick(&mut self, _vcx: &mut ViewMut<'_>) {}

    /// Where the rename field over the picked item goes (`None`: the view does not show it), for a view that
    /// [renames it](Self::renames_pick).
    fn rename_pick_at(&self, _vcx: &ViewRead<'_>) -> Option<Rect> {
        None
    }
}

/// A view state as its own type (for the app's few reads of one view's state until those go through sections);
/// every `'static` type has it.
pub trait ViewAny {
    fn as_any(&self) -> &dyn std::any::Any;
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

impl<T: std::any::Any> ViewAny for T {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// A view: every role at once. Every type that implements the roles is one.
pub trait ListView:
    ViewPaint + ViewMouse + ViewKeys + ViewDrop + ViewCommands + ViewLife + ViewQueries + ItemTargets + ViewRename + ViewAny
{
}

impl<T> ListView for T where
    T: ViewPaint
        + ViewMouse
        + ViewKeys
        + ViewDrop
        + ViewCommands
        + ViewLife
        + ViewQueries
        + ItemTargets
        + ViewRename
        + ViewAny
{
}
