//! The shelf in the window: its command bar button with the count (a drop target that puts files on the shelf), the
//! flyout that opens under it, the drop zone that slides in at the list's upper right while files are dragged, the
//! pinned panel in the right column, and the shelf's commands. Added items fly into the button or
//! the panel. The shelf itself is the process's (`crate::shelf`).

use super::Root;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use crate::app::shelf;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::shelf_view::{Mode, ShelfView, ShelfWindow};
use crate::toolbar::{self, Glyph, Item};
use filemar_fs::transfer::OpKind;
use filemar_i18n::t;
use filemar_i18n::tn;
use filemar_ui_base::anim::Anim;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, EntityId, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Styled as _, WeakEntity, Window, canvas, deferred, div,
    prelude::FluentBuilder as _, px,
};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

// A child module, so the flights see the shelf's fields.
mod fly;

/// Where something is on screen, written while painting and read by the next frame.
pub(super) type Spot = Rc<Cell<Option<Bounds<Pixels>>>>;

pub(super) struct ShelfPart {
    view: Entity<ShelfView>,
    /// The flyout is open (never while the shelf is pinned).
    open: bool,
    /// The command bar button and the pinned panel: where added items fly to.
    button: Spot,
    panel: Spot,
    /// Items flying into the shelf, and when the last one landed (the count bumps).
    flights: Vec<fly::Flight>,
    landed: Option<f64>,
    /// What is dragged over the window; for files that could go on the shelf the drop zone shows.
    dragging: DragOver,
    zone: Anim,
}

/// What a drag over the window carries, as the shelf sees it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DragOver {
    /// Nothing, or items the shelf cannot take.
    Nothing,
    /// Files that could go on the shelf.
    Takable,
}

impl DragOver {
    /// A drag whose items the shelf takes or not (`takes`).
    pub(super) fn of(takes: bool) -> DragOver {
        if takes { DragOver::Takable } else { DragOver::Nothing }
    }
}

/// The window as its shelf view sees it.
struct ShelfHost(WeakEntity<Root>);

impl ShelfWindow for ShelfHost {
    fn id(&self) -> EntityId {
        self.0.entity_id()
    }

    fn command(&self, cmd: Cmd, window: &mut Window, cx: &mut App) {
        if let Some(root) = self.0.upgrade() {
            root.update(cx, |root, cx| root.run_command(cmd, window, cx));
        }
    }

    fn reveal(&self, folder: PathBuf, name: Option<String>, window: &mut Window, cx: &mut App) {
        if let Some(root) = self.0.upgrade() {
            root.update(cx, |root, cx| {
                root.with_part(shelf::at, window, cx, |s, wcx| s.reveal(folder, name, wcx));
            });
        }
    }

    fn target(&self, cx: &App) -> Option<PathBuf> {
        self.0.upgrade().and_then(|r| ShelfPart::target(r.read(cx).win_read(), cx))
    }
}

impl ShelfPart {
    pub(super) fn new(cx: &mut Context<Root>) -> Self {
        let host = Rc::new(ShelfHost(cx.weak_entity()));
        ShelfPart {
            view: cx.new(|_| ShelfView::new(host)),
            open: false,
            button: Spot::default(),
            panel: Spot::default(),
            flights: Vec::new(),
            landed: None,
            dragging: DragOver::Nothing,
            zone: Anim::default(),
        }
    }

    /// Opens the flyout, or closes it when it is open.
    fn toggle_flyout(&mut self, cx: &mut Context<Root>) {
        if !self.open {
            crate::shelf::check(cx);
        }
        self.open = !self.open;
        self.view.update(cx, |v, cx| {
            v.set_mode(Mode::Flyout);
            cx.notify();
        });
        cx.notify();
    }

    /// Esc closes the flyout; returns whether it was open.
    pub(super) fn close_flyout(&mut self, cx: &mut Context<Root>) -> bool {
        let open = std::mem::replace(&mut self.open, false);
        if open {
            cx.notify();
        }
        open
    }

    /// A file drag carrying `over` moved over the window: the drop zone follows.
    pub(super) fn drag_moved(&mut self, over: DragOver, cx: &mut Context<Root>) {
        if self.dragging != over {
            self.dragging = over;
            cx.notify();
        }
    }

    /// Called while rendering: the shelf checks its items after finished operations, a drag that ended hides the
    /// drop zone, and the flyout closes while the shelf is pinned.
    pub(super) fn sync(&mut self, cx: &mut Context<Root>) {
        crate::shelf::follow_operations(cx);
        if !cx.has_active_drag() {
            self.dragging = DragOver::Nothing;
        }
        if pinned(cx) {
            self.open = false;
        }
    }

    /// The command bar's shelf button: the count of items on it, the flyout on a click, files dropped on it go
    /// on the shelf.
    pub(super) fn button(&self, p: &'static Palette, window: &mut Window, cx: &mut Context<Root>) -> AnyElement {
        let count = crate::shelf::get(cx).len();
        let checked = self.open || pinned(cx);
        let item = Item::icon("shelf", Glyph::Shelf).checked(checked).tooltip(toolbar::tooltip(
            t("shelf.title"),
            Some(Cmd::ShowShelf),
            cx,
        ));
        let spot = self.button.clone();
        let scale = self.badge_scale(window, cx);
        let badge = (count > 0).then(|| {
            let on_accent = p.on_accent();
            let size = m::SHELF_BADGE * scale;
            div()
                .absolute()
                .top(px(1.0 - (size - m::SHELF_BADGE) / 2.0))
                .right(px(1.0 - (size - m::SHELF_BADGE) / 2.0))
                .min_w(px(size))
                .h(px(size))
                .px(px(4.0 * scale))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(p.accent)
                .text_color(on_accent)
                .text_size(px(m::SHELF_BADGE_FONT * scale))
                .child(if count > 99 { "99+".to_owned() } else { count.to_string() })
        });
        let el = toolbar::button(item, p)
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|root, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    root.run_command(Cmd::ShowShelf, window, cx);
                }),
            )
            .children(badge)
            .child(canvas(move |b, _, _| spot.set(Some(b)), |_, _, _, _| {}).absolute().inset_0());
        crate::drop::shelf_target(el, mix(p.layer, p.accent, 0.3)).into_any_element()
    }

    /// While files are dragged: a zone at the list's upper right (under the button) that puts them on the shelf.
    /// Not while the shelf is pinned (its panel takes drops itself).
    pub(super) fn drop_zone(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> Option<AnyElement> {
        let show = self.dragging == DragOver::Takable && !pinned(cx);
        let now = filemar_ui_base::anim::now();
        let duration = filemar_ui_base::anim::duration(m::MOTION_MOVE, SettingsStore::read(cx));
        self.zone.set(if show { 1.0 } else { 0.0 }, now, duration);
        let shown = self.zone.get(now, duration);
        if self.zone.is_moving(now, duration) {
            filemar_ui_base::anim::request_frame(window, cx);
        }
        if shown <= 0.001 {
            return None;
        }
        let zone = div()
            .id("shelf-zone")
            .occlude()
            .absolute()
            .top(px(8.0 + (shown - 1.0) * m::SHELF_ZONE_HEIGHT))
            .right(px(8.0))
            .w(px(m::SHELF_ZONE_WIDTH))
            .h(px(m::SHELF_ZONE_HEIGHT))
            .opacity(shown)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(m::ICON_GAP))
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_2()
            .border_dashed()
            .border_color(mix(p.divider, p.accent, 0.6))
            .shadow_md()
            .child(toolbar::glyphs::icon(Glyph::Shelf, p.accent, false))
            .child(t("shelf.drop_label"));
        Some(crate::drop::shelf_target(zone, mix(p.popup, p.accent, 0.22)).into_any_element())
    }

    /// The shelf's view shows as the pinned panel.
    pub(super) fn show_as_panel(&self, cx: &mut Context<Root>) {
        self.view.update(cx, |v, cx| {
            if v.mode() != Mode::Panel {
                v.set_mode(Mode::Panel);
                cx.notify();
            }
        });
    }

    /// The pinned panel in the right column: `height` high below the preview pane (`None`: filling the column).
    pub(super) fn panel(&self, height: Option<f32>, p: &'static Palette) -> AnyElement {
        let spot = self.panel.clone();
        let panel = div()
            .id("shelf-panel")
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(p.layer)
            .when_some(height, |d, h| d.flex_none().h(px(h)))
            .when(height.is_none(), |d| d.flex_1())
            .child(self.view.clone())
            .child(canvas(move |b, _, _| spot.set(Some(b)), |_, _, _, _| {}).absolute().inset_0());
        crate::drop::shelf_target(panel, mix(p.layer, p.accent, 0.12)).into_any_element()
    }
}

/// Whether the shelf is pinned as a panel.
fn pinned(cx: &gpui::App) -> bool {
    SettingsStore::read(cx).layout.shelf_pinned
}

impl ShelfPart {
    /// The folder the shelf's items go to: the active list's, when it takes files.
    fn target(read: WinRead<'_>, cx: &App) -> Option<PathBuf> {
        let tab = read.tabs().strip().active_tab();
        if tab.is_jobs() || tab.terms().shell_tab() {
            return None;
        }
        let pane = read.active_pane()?;
        let list = pane.read(cx).shown(cx);
        let folder = list.folder();
        (list.place_kind().takes_items() && crate::shelf::accepts(folder)).then(|| folder.to_path_buf())
    }

    /// Shows `folder` in the active tab, with the item `select` selected.
    fn reveal(&mut self, folder: PathBuf, select: Option<String>, wcx: &mut WinCx<'_, '_>) {
        let (Some(pane), Some(folder)) = (wcx.read.active_pane(), crate::archive::place_of(&folder)) else { return };
        pane.update(wcx.cx, |p, cx| p.show_from_outside(folder, select.map(Into::into), cx));
        self.open = false;
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }

    /// The active list's selection goes on the shelf; it flies from the cursor item to the shelf.
    fn add_selection(&mut self, wcx: &mut WinCx<'_, '_>) {
        let Some(pane) = wcx.read.active_pane() else { return };
        let (items, from) = {
            let l = pane.read(wcx.cx).shown(wcx.cx);
            (l.targets().items, l.context_anchor())
        };
        if items.is_empty() {
            return;
        }
        let first = items[0].clone();
        let added = crate::shelf::add(items, wcx.cx);
        if added.added > 0 {
            let flying = self.fly(from, first, added.added, wcx);
            if !flying {
                wcx.request(WindowRequest::Message(tn!("shelf.added_n", added.added, added.added), false));
            }
        } else {
            wcx.request(WindowRequest::Message(tn!("shelf.already_n", added.present, added.present), false));
        }
    }

    /// "Copy here" / "Move here": the shelf into the active list's folder, as one operation.
    fn transfer(&mut self, kind: OpKind, wcx: &mut WinCx<'_, '_>) {
        let Some(target) = Self::target(wcx.read, wcx.cx) else { return };
        let id = wcx.read.id().to_owned();
        match crate::shelf::transfer(kind, target, &id, wcx.cx) {
            crate::shelf::Started::Ok => {
                self.open = false;
                wcx.request(WindowRequest::FocusList);
            }
            crate::shelf::Started::AlreadyThere => {
                wcx.request(WindowRequest::Message(t("shelf.all_here").to_owned(), false));
            }
            crate::shelf::Started::Nothing => wcx.request(WindowRequest::Message(t("shelf.nothing").to_owned(), true)),
        }
    }
}

impl CommandTarget for ShelfPart {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            Cmd::AddToShelf => self.add_selection(wcx),
            Cmd::ShelfCopyHere => self.transfer(OpKind::Copy, wcx),
            Cmd::ShelfMoveHere => self.transfer(OpKind::Move, wcx),
            Cmd::ClearShelf => crate::shelf::clear(wcx.cx),
            // Pinned, the shelf shows as a panel: Show shelf unpins it.
            Cmd::ShowShelf if pinned(wcx.cx) => toggle_pinned(wcx.cx),
            Cmd::ShowShelf => self.toggle_flyout(wcx.cx),
            Cmd::PinShelf => {
                toggle_pinned(wcx.cx);
                self.close_flyout(wcx.cx);
            }
            _ => {}
        }
        wcx.request(WindowRequest::Notify);
    }

    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        let shelf = crate::shelf::get(cx);
        Some(match cmd {
            Cmd::AddToShelf => read.active_list().is_some_and(|l| {
                let l = l.read(cx);
                let from = l.place().is_some_and(|p| {
                    !matches!(p, filemar_fs::path::Place::Trash | filemar_fs::path::Place::ThisPc)
                        && !matches!(p, filemar_fs::path::Place::Archive(_))
                });
                l.has_selection() && from
            }),
            Cmd::ShelfCopyHere | Cmd::ShelfMoveHere => !shelf.is_empty() && Self::target(read, cx).is_some(),
            Cmd::ClearShelf => !shelf.is_empty(),
            Cmd::ShowShelf | Cmd::PinShelf => true,
            _ => return None,
        })
    }

    fn checked(&self, cmd: Cmd, _: WinRead<'_>, cx: &App) -> Option<bool> {
        match cmd {
            Cmd::ShowShelf => Some(self.open || pinned(cx)),
            Cmd::PinShelf => Some(pinned(cx)),
            _ => None,
        }
    }
}

impl ShelfPart {
    /// The open flyout under the button (on the right below the bars when the command bar is hidden); hidden while
    /// a drag runs, so it does not cover the targets.
    pub(super) fn flyout(
        &self,
        command_bar: bool,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> Option<AnyElement> {
        if !self.open || cx.has_active_drag() {
            return None;
        }
        let viewport = window.viewport_size();
        let button = self.button.get().filter(|_| command_bar);
        let width = px(m::SHELF_FLYOUT_WIDTH);
        let (top, right_edge) = match button {
            Some(b) => (b.bottom() + px(4.0), b.right()),
            None => (px(m::TITLE_BAR_HEIGHT + m::NAV_BAR_HEIGHT), viewport.width - px(8.0)),
        };
        let left = (right_edge - width).max(px(8.0));
        let max_height = (viewport.height * m::SHELF_FLYOUT_MAX_SHARE).min(viewport.height - top - px(8.0));
        let spot = self.button.clone();
        let flyout = div()
            .id("shelf-flyout")
            .occlude()
            .absolute()
            .top(top)
            .left(left)
            .w(width)
            .h(px(self.view.read(cx).wanted_height(cx)).min(max_height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.text, 0.2))
            .shadow_lg()
            .on_mouse_down_out(cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                // A press on the button toggles it itself.
                if spot.get().is_some_and(|b| b.contains(&e.position)) {
                    return;
                }
                root.with_part(at, window, cx, |s, wcx| s.close_flyout(wcx.cx));
            }))
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(self.view.clone());
        Some(deferred(flyout).with_priority(1).into_any_element())
    }
}
/// Pins the shelf as a panel, or unpins it.
fn toggle_pinned(cx: &mut gpui::App) {
    let on = !pinned(cx);
    SettingsStore::change(cx, |s| {
        s.layout.shelf_pinned = on;
    });
    if on {
        crate::shelf::check(cx);
    }
}

pub(super) use super::side_panes::shelf_at as at;
