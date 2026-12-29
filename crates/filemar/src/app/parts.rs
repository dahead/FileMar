//! The window's bars as cached views: title bar with the tabs, navigation bar, command bar, navigation pane and
//! status bar. GPUI renders the window's root on every frame, so without them a hovered row or a new thumbnail in
//! the list built every bar again. A part is an entity whose render asks [`Root`] for its bar; GPUI reuses its last
//! output until the part is notified: when `Root` notifies (it observes `Root`), when one of its own elements asks
//! (hover, animation, a text field inside it) and on a refresh of the whole window (focus, settings, drags, the
//! background repaint). A list's changes reach the bars only when [`FileList::chrome_stamp`] changes (`Root`
//! observes its lists through [`observe_list`]).
//!
//! [`FileList::chrome_stamp`]: crate::list::ShownList::chrome_stamp

use super::Root;
use super::frame;
use super::nav_pane;
use super::navigator;
use super::search_ui;
use super::search_ui::SearchUi;
use super::status_bar;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::list::ListPane;
use filemar_core::toolbar::ToolbarGroup;
use filemar_ui_base::theme::{self, Palette, metrics as m};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, StyleRefinement,
    Styled as _, Subscription, WeakEntity, Window, div, px,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    TitleBar,
    NavBar,
    CommandBar,
    Sidebar,
    StatusBar,
}

pub(super) struct Part {
    root: WeakEntity<Root>,
    kind: Kind,
    _observe: Subscription,
}

impl Render for Part {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let Some(root) = self.root.upgrade() else { return div().into_any_element() };
        root.update(cx, |root, cx| {
            let p = theme::palette_behind(SettingsStore::read(cx).appearance.theme, window, cx);
            match kind {
                Kind::TitleBar => {
                    // The workspace's tab bar inside the frame's title bar.
                    let (area, font) = (super::title_bar::tab_area(p, window, cx), root.bars.frame().font());
                    let tabs = root
                        .with_part(workspace::at, window, cx, |w, wcx| super::tab_bar::render(w, area, font, p, wcx));
                    root.with_part(frame::at, window, cx, |f, wcx| f.title_bar(tabs, p, wcx))
                }
                Kind::NavBar => {
                    // The search part's box at the right end of the navigator's bar.
                    let search = root.with_part(search_ui::at, window, cx, SearchUi::search_box);
                    let font = root.bars.frame().font();
                    root.with_part(navigator::at, window, cx, |n, wcx| n.render(search, font, p, wcx))
                }
                Kind::CommandBar => {
                    // The filter with its chips, unless its group is hidden, and the shelf's button, inside the
                    // menus' command bar.
                    let fit = root.bars.menus().tools().fit().clone();
                    let filter = root
                        .win_read()
                        .toolbar_group_shown(ToolbarGroup::Filter, cx)
                        .then(|| root.with_part(search_ui::at, window, cx, |s, wcx| s.filter_section(p, &fit, wcx)));
                    let shelf = root.panes.shelf().button(p, window, cx);
                    let inputs = super::toolbar::CommandBarInputs { filter, shelf };
                    let states = super::command_state::CommandStates::of(root, window, cx);
                    root.bars.menus().command_bar(p, inputs, &states, window, cx).into_any_element()
                }
                Kind::Sidebar => root.with_part(nav_pane::at, window, cx, |pane, wcx| pane.render(p, wcx)),
                Kind::StatusBar => {
                    // The status part's bar with what other parts show in it, the window's move handle and grip.
                    let sidebar = if SettingsStore::read(cx).layout.show_sidebar {
                        root.panes.pane().sidebar_width() + 2.0 * p.pane_gap()
                    } else {
                        0.0
                    };
                    let (message, ops) = (root.transfers.message_element(p), super::ops_view::ops_status(p, cx));
                    let row = root.workspace.split.row_width();
                    let inputs = super::status_bar::StatusInputs { sidebar, row, message, ops };
                    let bar = root.with_part(status_bar::at, window, cx, |s, wcx| s.render(p, inputs, wcx));
                    let grip = super::frame::resize_grip(p, window);
                    super::frame::move_handle(bar, window, cx).children(grip).into_any_element()
                }
            }
        })
    }
}

/// The parts of one window, made at its first render (they need the window's `Root` entity).
pub(super) struct Parts {
    title: Entity<Part>,
    nav: Entity<Part>,
    command: Entity<Part>,
    sidebar: Entity<Part>,
    status: Entity<Part>,
}

impl Parts {
    pub(super) fn new(cx: &mut Context<Root>) -> Self {
        let root = cx.entity();
        let mut part = |kind| {
            let root = root.clone();
            cx.new(|cx| Part { root: root.downgrade(), kind, _observe: cx.observe(&root, |_, _, cx| cx.notify()) })
        };
        Parts {
            title: part(Kind::TitleBar),
            nav: part(Kind::NavBar),
            command: part(Kind::CommandBar),
            sidebar: part(Kind::Sidebar),
            status: part(Kind::StatusBar),
        }
    }
}

/// A bar `height` high across the window.
fn row(height: f32) -> StyleRefinement {
    StyleRefinement::default().flex_none().w_full().h(px(height))
}

impl Parts {
    /// The cached view of bar `kind` (the navigation pane `sidebar_width` wide).
    pub(super) fn element(&self, kind: Kind, sidebar_width: f32, p: &Palette) -> AnyElement {
        let (part, style) = match kind {
            Kind::TitleBar => (&self.title, row(super::title_bar::height(p))),
            Kind::NavBar => (&self.nav, row(m::NAV_BAR_HEIGHT)),
            Kind::CommandBar => (&self.command, row(m::COMMAND_BAR_HEIGHT)),
            Kind::StatusBar => (&self.status, row(m::STATUS_BAR_HEIGHT)),
            Kind::Sidebar => (&self.sidebar, StyleRefinement::default().flex_none().h_full().w(px(sidebar_width))),
        };
        part.clone().cached(style).into_any_element()
    }
}

/// Follows `list` (a tab's, also the other half of a split view): the window's bars are built again only when what
/// they show of it changed, not for every repaint of the list.
pub(super) fn observe_list(pane: &Entity<ListPane>, cx: &mut Context<Root>) -> Subscription {
    let (list, weak) = (pane.read(cx).list().clone(), pane.downgrade());
    let mut seen = pane.read(cx).shown(cx).chrome_stamp();
    cx.observe(&list, move |_, _, cx| {
        let Some(pane) = weak.upgrade() else { return };
        let stamp = pane.read(cx).shown(cx).chrome_stamp();
        if stamp != seen {
            seen = stamp;
            cx.notify();
        }
    })
}
