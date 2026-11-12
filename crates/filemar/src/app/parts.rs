//! The window's bars as cached views: title bar with the tabs, navigation bar, command bar, navigation pane and
//! status bar. GPUI renders the window's root on every frame, so without them a hovered row or a new thumbnail in
//! the list built every bar again. A part is an entity whose render asks [`Root`] for its bar; GPUI reuses its last
//! output until the part is notified: when `Root` notifies (it observes `Root`), when one of its own elements asks
//! (hover, animation, a text field inside it) and on a refresh of the whole window (focus, settings, drags, the
//! background repaint). A list's changes reach the bars only when [`FileList::chrome_stamp`] changes (`Root`
//! observes its lists through [`Root::observe_list`]).
//!
//! [`FileList::chrome_stamp`]: crate::list::FileList::chrome_stamp

use super::Root;
use crate::list::FileList;
use crate::shared::Shared;
use crate::theme::{self, metrics as m};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, Render, StyleRefinement, Styled as _, Subscription,
    WeakEntity, Window, div, px,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    TitleBar,
    NavBar,
    CommandBar,
    PluginToolbars,
    Sidebar,
    StatusBar,
}

pub(super) struct Part {
    root: WeakEntity<Root>,
    kind: Kind,
    _observe: Subscription,
}

thread_local! {
    /// Bars built so far (the self-test checks that a change of the list alone builds none).
    static BUILT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many bars were built since the start.
pub fn bars_built() -> u64 {
    BUILT.get()
}

impl Render for Part {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        BUILT.set(BUILT.get() + 1);
        let kind = self.kind;
        let Some(root) = self.root.upgrade() else { return div().into_any_element() };
        root.update(cx, |root, cx| {
            let p = theme::palette(Shared::get(cx).settings.theme, window);
            match kind {
                Kind::TitleBar => root.title_bar(p, window, cx).into_any_element(),
                Kind::NavBar => root.nav_bar(p, window, cx).into_any_element(),
                Kind::CommandBar => root.command_bar(p, window, cx).into_any_element(),
                Kind::PluginToolbars => root.plugin_toolbars(p, window, cx).unwrap_or_else(|| div().into_any_element()),
                Kind::Sidebar => root.sidebar_pane(p, window, cx),
                Kind::StatusBar => root.status_bar(p, window, cx).into_any_element(),
            }
        })
    }
}

/// The parts of one window, made at its first render (they need the window's `Root` entity).
pub(super) struct Parts {
    title: Entity<Part>,
    nav: Entity<Part>,
    command: Entity<Part>,
    toolbars: Entity<Part>,
    sidebar: Entity<Part>,
    status: Entity<Part>,
}

impl Parts {
    fn new(cx: &mut Context<Root>) -> Self {
        let root = cx.entity();
        let mut part = |kind| {
            let root = root.clone();
            cx.new(|cx| Part { root: root.downgrade(), kind, _observe: cx.observe(&root, |_, _, cx| cx.notify()) })
        };
        Parts {
            title: part(Kind::TitleBar),
            nav: part(Kind::NavBar),
            command: part(Kind::CommandBar),
            toolbars: part(Kind::PluginToolbars),
            sidebar: part(Kind::Sidebar),
            status: part(Kind::StatusBar),
        }
    }
}

/// A bar `height` high across the window.
fn row(height: f32) -> StyleRefinement {
    StyleRefinement::default().flex_none().w_full().h(px(height))
}

impl Root {
    fn parts(&mut self, cx: &mut Context<Self>) -> &Parts {
        self.parts.get_or_insert_with(|| Parts::new(cx))
    }

    pub(super) fn title_part(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.parts(cx).title.clone().cached(row(m::TITLE_BAR_HEIGHT)).into_any_element()
    }

    pub(super) fn nav_part_element(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.parts(cx).nav.clone().cached(row(m::NAV_BAR_HEIGHT)).into_any_element()
    }

    pub(super) fn command_part(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.parts(cx).command.clone().cached(row(m::COMMAND_BAR_HEIGHT)).into_any_element()
    }

    /// The plugins' toolbars below the command bar, when one of them has buttons.
    pub(super) fn plugin_toolbars_part(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shared = Shared::get(cx);
        let (ui, hidden) = (&shared.plugins.ui, &shared.settings.hidden_plugin_toolbars);
        let shown = ui.toolbars().iter().any(|t| !hidden.contains(&t.key) && ui.toolbar_buttons(t).next().is_some());
        shown.then(|| self.parts(cx).toolbars.clone().cached(row(m::COMMAND_BAR_HEIGHT)).into_any_element())
    }

    pub(super) fn status_part(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.parts(cx).status.clone().cached(row(m::STATUS_BAR_HEIGHT)).into_any_element()
    }

    pub(super) fn sidebar_part(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let width = self.chrome.sidebar_width;
        let style = StyleRefinement::default().flex_none().h_full().w(px(width));
        self.parts(cx).sidebar.clone().cached(style).into_any_element()
    }

    /// Follows `list` (a tab's or the second list): the bars are built again only when what they show of it
    /// changed, not for every repaint of the list.
    pub(super) fn observe_list(&mut self, list: &Entity<FileList>, cx: &mut Context<Self>) -> Subscription {
        let mut seen = list.read(cx).chrome_stamp();
        cx.observe(list, move |_, list, cx| {
            let stamp = list.read(cx).chrome_stamp();
            if stamp != seen {
                seen = stamp;
                cx.notify();
            }
        })
    }
}
