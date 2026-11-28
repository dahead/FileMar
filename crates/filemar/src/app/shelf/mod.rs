//! The shelf in the window: its command bar button with the count (a drop target that puts files on the shelf), the
//! flyout that opens under it, the drop zone that slides in at the list's upper right while files are dragged, the
//! pinned panel in the right column (`side_column.rs`), and the shelf's commands. Added items fly into the button or
//! the panel (`fly.rs`). The shelf itself is the process's (`crate::shelf`).

use super::Root;
use crate::anim::Anim;
use crate::commands::Cmd;
use crate::shared::Shared;
use crate::shelf_view::{Mode, ShelfView, ShelfWindow};
use crate::theme::{Palette, metrics as m, mix};
use crate::toolbar::{self, Glyph, Item};
use filemar_fs::transfer::OpKind;
use filemar_i18n::t;
use filemar_i18n::tn;
use gpui::{
    AnyElement, App, AppContext as _, BorrowAppContext as _, Bounds, Context, Entity, EntityId,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Styled as _,
    WeakEntity, Window, canvas, deferred, div, prelude::FluentBuilder as _, px,
};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

// A child module, so the flights see the shelf's fields.
mod fly;

/// Where something is on screen, written while painting and read by the next frame.
pub(super) type Spot = Rc<Cell<Option<Bounds<Pixels>>>>;

pub(super) struct ShelfUi {
    view: Entity<ShelfView>,
    /// The flyout is open (never while the shelf is pinned).
    open: bool,
    /// The command bar button and the pinned panel: where added items fly to.
    button: Spot,
    panel: Spot,
    /// Items flying into the shelf (`fly.rs`), and when the last one landed (the count bumps).
    flights: Vec<fly::Flight>,
    landed: Option<f64>,
    /// Files that could go on the shelf are being dragged over the window: the drop zone shows.
    dragging: bool,
    zone: Anim,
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
            root.update(cx, |root, cx| root.shelf_reveal(folder, name, window, cx));
        }
    }

    fn target(&self, cx: &App) -> Option<PathBuf> {
        self.0.upgrade().and_then(|r| r.read(cx).shelf_target(cx))
    }
}

impl ShelfUi {
    pub(super) fn new(cx: &mut Context<Root>) -> Self {
        let host = Rc::new(ShelfHost(cx.weak_entity()));
        ShelfUi {
            view: cx.new(|_| ShelfView::new(host)),
            open: false,
            button: Spot::default(),
            panel: Spot::default(),
            flights: Vec::new(),
            landed: None,
            dragging: false,
            zone: Anim::default(),
        }
    }

    /// Check marks of the shelf commands (`None` for other commands).
    pub(super) fn command_checked(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        match cmd {
            Cmd::ShowShelf => Some(self.open || pinned(cx)),
            Cmd::PinShelf => Some(pinned(cx)),
            _ => None,
        }
    }

    pub(super) fn set_open(&mut self, open: bool, cx: &mut Context<Root>) {
        if open && !self.open {
            crate::shelf::check(cx);
        }
        self.open = open;
        self.view.update(cx, |v, cx| {
            v.mode = Mode::Flyout;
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

    /// A file drag moved over the window (`takes`: the shelf could take its items): the drop zone follows.
    pub(super) fn drag_moved(&mut self, takes: bool, cx: &mut Context<Root>) {
        if self.dragging != takes {
            self.dragging = takes;
            cx.notify();
        }
    }

    /// Called while rendering: the shelf checks its items after finished operations, a drag that ended hides the
    /// drop zone, and the flyout closes while the shelf is pinned.
    pub(super) fn sync(&mut self, cx: &mut Context<Root>) {
        crate::shelf::follow_operations(cx);
        if self.dragging && !cx.has_active_drag() {
            self.dragging = false;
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
            let on_accent = if p.dark { gpui::black() } else { gpui::white() };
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
        let show = self.dragging && !pinned(cx);
        let now = crate::anim::now();
        let duration = crate::anim::duration(m::MOTION_MOVE, &Shared::get(cx).settings);
        self.zone.set(if show { 1.0 } else { 0.0 }, now, duration);
        let shown = self.zone.get(now, duration);
        if self.zone.is_moving(now, duration) {
            crate::anim::request_frame(window, cx);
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
            if v.mode != Mode::Panel {
                v.mode = Mode::Panel;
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
    Shared::get(cx).settings.shelf_pinned
}

impl Root {
    /// The folder the shelf's items go to: the active list's, when it takes files.
    pub(crate) fn shelf_target(&self, cx: &gpui::App) -> Option<PathBuf> {
        let tab = self.tabs.active_tab();
        if tab.is_jobs() || tab.terms.shell_tab {
            return None;
        }
        let list = self.active_list()?;
        let list = list.read(cx);
        let folder = list.folder();
        (!list.is_read_only() && crate::shelf::accepts(folder)).then(|| folder.to_path_buf())
    }

    /// Shows `folder` in the active tab, with the item `select` selected.
    pub(crate) fn shelf_reveal(
        &mut self,
        folder: PathBuf,
        select: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(list) = self.active_list() else { return };
        list.update(cx, |l, cx| l.show_from_outside(folder, select, cx));
        self.shelf.open = false;
        self.focus_list(window, cx);
        cx.notify();
    }

    /// Whether a shelf command can run now (`None` for other commands).
    pub(super) fn shelf_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let shelf = crate::shelf::get(cx);
        Some(match cmd {
            Cmd::AddToShelf => self.active_list().is_some_and(|l| {
                let l = l.read(cx);
                let kind = l.place().kind();
                l.has_selection() && !kind.is_trash() && !kind.is_this_pc() && !kind.in_archive()
            }),
            Cmd::ShelfCopyHere | Cmd::ShelfMoveHere => !shelf.is_empty() && self.shelf_target(cx).is_some(),
            Cmd::ClearShelf => !shelf.is_empty(),
            Cmd::ShowShelf | Cmd::PinShelf => true,
            _ => return None,
        })
    }

    pub(super) fn run_shelf_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        match cmd {
            Cmd::AddToShelf => self.add_selection_to_shelf(window, cx),
            Cmd::ShelfCopyHere => self.shelf_transfer(OpKind::Copy, window, cx),
            Cmd::ShelfMoveHere => self.shelf_transfer(OpKind::Move, window, cx),
            Cmd::ClearShelf => crate::shelf::clear(cx),
            Cmd::ShowShelf if pinned(cx) => set_pinned(false, cx),
            Cmd::ShowShelf => self.shelf.set_open(!self.shelf.open, cx),
            Cmd::PinShelf => {
                set_pinned(!pinned(cx), cx);
                self.shelf.set_open(false, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// The active list's selection goes on the shelf; it flies from the cursor item to the shelf.
    fn add_selection_to_shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let (items, from) = {
            let l = list.read(cx);
            (l.selected_items(), l.context_anchor())
        };
        if items.is_empty() {
            return;
        }
        let first = items[0].clone();
        let added = crate::shelf::add(items, cx);
        if added.added > 0 {
            let flying = self.fly_to_shelf(from, first, added.added, window, cx);
            if !flying {
                self.show_message(tn!("shelf.added_n", added.added, added.added), false, cx);
            }
        } else {
            self.show_message(tn!("shelf.already_n", added.present, added.present), false, cx);
        }
    }

    /// "Copy here" / "Move here": the shelf into the active list's folder, as one operation.
    fn shelf_transfer(&mut self, kind: OpKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.shelf_target(cx) else { return };
        let id = self.id.clone();
        match crate::shelf::transfer(kind, target, &id, cx) {
            crate::shelf::Started::Ok => {
                self.shelf.open = false;
                self.focus_list(window, cx);
            }
            crate::shelf::Started::AlreadyThere => self.show_message(t("shelf.all_here").to_owned(), false, cx),
            crate::shelf::Started::Nothing => self.show_message(t("shelf.nothing").to_owned(), true, cx),
        }
    }

    /// The open flyout under the button (on the right below the bars when the command bar is hidden); hidden while
    /// a drag runs, so it does not cover the targets.
    pub(super) fn shelf_flyout(
        &self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.shelf.open || cx.has_active_drag() {
            return None;
        }
        let viewport = window.viewport_size();
        let button = self.shelf.button.get().filter(|_| self.command_bar_shown(cx));
        let width = px(m::SHELF_FLYOUT_WIDTH);
        let (top, right_edge) = match button {
            Some(b) => (b.bottom() + px(4.0), b.right()),
            None => (px(m::TITLE_BAR_HEIGHT + m::NAV_BAR_HEIGHT), viewport.width - px(8.0)),
        };
        let left = (right_edge - width).max(px(8.0));
        let max_height = (viewport.height * m::SHELF_FLYOUT_MAX_SHARE).min(viewport.height - top - px(8.0));
        let spot = self.shelf.button.clone();
        let flyout = div()
            .id("shelf-flyout")
            .occlude()
            .absolute()
            .top(top)
            .left(left)
            .w(width)
            .h(px(self.shelf.view.read(cx).wanted_height(cx)).min(max_height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.text, 0.2))
            .shadow_lg()
            .on_mouse_down_out(cx.listener(move |root, e: &MouseDownEvent, _, cx| {
                // A press on the button toggles it itself.
                if spot.get().is_some_and(|b| b.contains(&e.position)) {
                    return;
                }
                root.shelf.close_flyout(cx);
            }))
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(self.shelf.view.clone());
        Some(deferred(flyout).with_priority(1).into_any_element())
    }
}

fn set_pinned(on: bool, cx: &mut gpui::App) {
    cx.update_global::<Shared, _>(|s, cx| {
        s.settings.shelf_pinned = on;
        s.save_settings(cx);
    });
    if on {
        crate::shelf::check(cx);
    }
}
