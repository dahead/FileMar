//! The plugins' surfaces in this window (API 0.9, `abi::surface`): which view the active tab shows (filemar's or a
//! plugin's – picked in the View menu, the command palette and per tab; in a level of a plugin's root whose profile
//! offers none of filemar's views, its first view), the pages of the preview pane and the panes at the bottom of
//! the navigation pane; one [`SurfaceView`] per surface, and what they ask for. The plugins hear where the window
//! shows them (`plugins::surfaces::shown`).

use super::Root;
use crate::commands::{Cmd, Command};
use crate::plugins::surfaces::{self, Def, Key};
use crate::shared::Shared;
use crate::sidebar::SideAction;
use crate::surface::{SurfaceEvent, SurfaceView};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_plugin_api::abi::{
    ACTIVATE_DEFAULT, CAN_ACTIVATE, CAN_READ, NODE_TYPE_CONTAINER, SURFACE_NAVIGATION_PANE, SURFACE_PREVIEW_PANE,
    SURFACE_VIEW,
};
use gpui::{
    AnyElement, AnyView, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct SurfacesUi {
    views: HashMap<Key, (Entity<SurfaceView>, Subscription)>,
    /// The view the user picked per tab (by tab id): a plugin's surface, or `None` for filemar's.
    tab_views: HashMap<u64, Option<Key>>,
    /// The page of the preview pane the user picked: a plugin's surface; `None`: filemar's preview.
    preview_page: Option<Key>,
    /// Panes of the navigation pane the user collapsed.
    collapsed: HashSet<Key>,
    /// What the plugins last heard this window shows.
    told: Vec<(Key, String)>,
}

impl Root {
    /// What the active tab's list shows; `None` for a file's or a shell's tab.
    fn surface_folder(&self, cx: &gpui::App) -> Option<PathBuf> {
        let tab = self.tabs.active_tab();
        if tab.is_file() || tab.terms.shell_tab {
            return None;
        }
        Some(tab.list.as_ref().map_or_else(|| tab.path.clone(), |l| l.read(cx).folder().to_path_buf()))
    }

    /// The surfaces of `place` that go with the active list.
    fn surfaces_of(&self, place: u32, cx: &gpui::App) -> Vec<Arc<Def>> {
        match self.surface_folder(cx) {
            Some(folder) if surfaces::any() => surfaces::for_list(place, &folder),
            _ => Vec::new(),
        }
    }

    /// The plugin's view the active tab shows; `None`: its list.
    pub(super) fn active_view_surface(&self, cx: &gpui::App) -> Option<Arc<Def>> {
        let views = self.surfaces_of(SURFACE_VIEW, cx);
        if views.is_empty() {
            return None;
        }
        let first = || {
            let folder = self.surface_folder(cx)?;
            (!surfaces::builtin_views(&folder)).then(|| views[0].clone())
        };
        match self.surfaces.tab_views.get(&self.tabs.active_tab().id) {
            Some(Some(key)) => views.iter().find(|d| d.key == *key).cloned().or_else(first),
            Some(None) | None => first(),
        }
    }

    /// The entity that shows `def` in this window, made at its first show and again when it was registered anew.
    fn surface_entity(&mut self, def: &Arc<Def>, window: &mut Window, cx: &mut Context<Self>) -> Entity<SurfaceView> {
        if let Some((view, _)) = self.surfaces.views.get(&def.key)
            && Arc::ptr_eq(&view.read(cx).def, def)
        {
            return view.clone();
        }
        let (def, id) = (def.clone(), self.id.clone());
        let view = cx.new(|cx| SurfaceView::new(def.clone(), id, window, cx));
        let sub = cx.subscribe_in(&view, window, |root, view, e: &SurfaceEvent, window, cx| {
            let plugin = view.read(cx).def.key.plugin.clone();
            root.surface_event(&plugin, e, window, cx);
        });
        self.surfaces.views.insert(def.key.clone(), (view.clone(), sub));
        view
    }

    /// The plugin's view in place of the active tab's list, while the tab shows one.
    pub(super) fn surface_view_element(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let def = self.active_view_surface(cx)?;
        Some(self.surface_entity(&def, window, cx).into_any_element())
    }

    /// The user picks the active tab's view: a plugin's (`Some`) or filemar's (`None`, the View commands).
    pub(super) fn pick_view_surface(&mut self, key: Option<Key>, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tabs.active_tab().id;
        self.surfaces.tab_views.insert(tab, key);
        match self.active_view_surface(cx) {
            Some(def) => {
                let view = self.surface_entity(&def, window, cx);
                view.update(cx, |v, cx| v.focus_in(window, cx));
            }
            None => self.focus_list(window, cx),
        }
        cx.notify();
    }

    /// The plugins' views that go with the active list, for the View menu and the command palette: (key, title,
    /// shown now).
    pub(super) fn view_surface_choices(&self, cx: &gpui::App) -> Vec<(Key, String, bool)> {
        let active = self.active_view_surface(cx).map(|d| d.key.clone());
        let views = self.surfaces_of(SURFACE_VIEW, cx);
        views.iter().map(|d| (d.key.clone(), d.surface.title.clone(), active.as_ref() == Some(&d.key))).collect()
    }

    /// The View menu's entries for the plugins' views, checked like filemar's.
    pub(super) fn view_surface_entries(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let entity = cx.entity();
        self.view_surface_choices(cx)
            .into_iter()
            .map(|(key, title, on)| {
                let entity = entity.clone();
                MenuEntry::item(title, move |window, cx| {
                    let key = key.clone();
                    entity.update(cx, |root, cx| root.pick_view_surface(Some(key), window, cx));
                })
                .checked(on)
            })
            .collect()
    }

    /// The pages of the preview pane besides filemar's preview: (titles with filemar's first, the picked one, its
    /// view); `None` when no surface goes with the active list.
    pub(super) fn preview_surface_pages(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Vec<String>, usize, Option<AnyView>)> {
        let pages = self.surfaces_of(SURFACE_PREVIEW_PANE, cx);
        if pages.is_empty() {
            return None;
        }
        let picked = self.surfaces.preview_page.as_ref().and_then(|k| pages.iter().position(|d| d.key == *k));
        let view = picked.map(|at| AnyView::from(self.surface_entity(&pages[at], window, cx)));
        let titles = std::iter::once(t("Preview").to_owned()).chain(pages.iter().map(|d| d.surface.title.clone()));
        Some((titles.collect(), picked.map_or(0, |at| at + 1), view))
    }

    /// The user picked page `index` of the preview pane (0: filemar's preview).
    pub(super) fn pick_preview_page(&mut self, index: usize, cx: &mut Context<Self>) {
        let pages = self.surfaces_of(SURFACE_PREVIEW_PANE, cx);
        self.surfaces.preview_page = index.checked_sub(1).and_then(|at| pages.get(at)).map(|d| d.key.clone());
        cx.notify();
    }

    /// The plugins' panes at the bottom of the navigation pane: a header that collapses each, and its content.
    pub(super) fn sidebar_surface_panes(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let panes = self.surfaces_of(SURFACE_NAVIGATION_PANE, cx);
        let mut out = Vec::with_capacity(panes.len());
        for (index, def) in panes.iter().enumerate() {
            let collapsed = self.surfaces.collapsed.contains(&def.key);
            let key = def.key.clone();
            let header = div()
                .id(("surface_pane_header", index))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .h(px(m::SIDEBAR_ROW_HEIGHT))
                .px(px(10.0))
                .border_t_1()
                .border_color(p.divider)
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text_secondary)
                .cursor_pointer()
                .hover(|s| s.bg(mix(p.content, p.text, 0.06)))
                .child(if collapsed { "▸" } else { "▾" })
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(def.surface.title.clone()))
                .on_click(cx.listener(move |root, _, _, cx| {
                    if !root.surfaces.collapsed.remove(&key) {
                        root.surfaces.collapsed.insert(key.clone());
                    }
                    cx.notify();
                }));
            out.push(header.into_any_element());
            if !collapsed {
                let view = self.surface_entity(def, window, cx);
                out.push(div().flex_none().h(px(m::SURFACE_PANE_MAX_HEIGHT)).child(view).into_any_element());
            }
        }
        out
    }

    /// Tells the plugins where this window shows their surfaces now (only when that changed), and drops the
    /// entities of surfaces that are gone.
    pub(super) fn sync_surfaces(&mut self, cx: &mut Context<Self>) {
        if !surfaces::any() && self.surfaces.told.is_empty() && self.surfaces.views.is_empty() {
            return;
        }
        let folder = self.surface_folder(cx).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let settings = &Shared::get(cx).settings;
        let (preview, sidebar) = (settings.show_preview, settings.show_sidebar);
        let mut now: Vec<(Key, String)> = Vec::new();
        if let Some(def) = self.active_view_surface(cx) {
            now.push((def.key.clone(), folder.clone()));
        }
        if preview && let Some(key) = &self.surfaces.preview_page {
            let pages = self.surfaces_of(SURFACE_PREVIEW_PANE, cx);
            if pages.iter().any(|d| d.key == *key) {
                now.push((key.clone(), folder.clone()));
            }
        }
        if sidebar {
            let panes = self.surfaces_of(SURFACE_NAVIGATION_PANE, cx);
            let open = panes.iter().filter(|d| !self.surfaces.collapsed.contains(&d.key));
            now.extend(open.map(|d| (d.key.clone(), folder.clone())));
        }
        self.surfaces.views.retain(|key, _| surfaces::get(key).is_some());
        if self.surfaces.tab_views.len() > self.tabs.tabs.len() {
            // Closed tabs.
            let tabs = &self.tabs.tabs;
            self.surfaces.tab_views.retain(|id, _| tabs.iter().any(|t| t.id == *id));
        }
        if now == self.surfaces.told {
            return;
        }
        let told = surfaces::shown::window_shows(&self.id, now.clone());
        self.surfaces.told = now;
        let plugins = &Shared::get(cx).plugins;
        for (plugin, event) in told {
            plugins.send_event(&plugin, event);
        }
    }

    /// Carries out what a surface of `plugin` asks for.
    fn surface_event(&mut self, plugin: &str, e: &SurfaceEvent, window: &mut Window, cx: &mut Context<Self>) {
        match e {
            SurfaceEvent::Open { path, node_type, container } => {
                self.open_surface_node(plugin, path.clone(), node_type, *container, cx);
            }
            SurfaceEvent::OpenInNewTab(path) => self.side_action(SideAction::GoNewTab(path.clone()), window, cx),
            SurfaceEvent::Menu { nodes, at } => {
                let entries = self.surface_menu(plugin, nodes, cx);
                self.open_menu(entries, *at, window, cx);
            }
            SurfaceEvent::OpenTarget(path) => self.plugin_open(path.clone(), window, cx),
            SurfaceEvent::TargetMenu { targets, at } => self.canvas_target_menu(targets.clone(), *at, window, cx),
        }
    }

    /// Opens a node of a surface by what it is: a container in the active list; any other node activated as its
    /// type says (its plugin's activation, or contents filemar opens in a program) – nothing where it says neither.
    fn open_surface_node(
        &mut self,
        plugin: &str,
        path: PathBuf,
        node_type: &str,
        container: bool,
        cx: &mut Context<Self>,
    ) {
        if container {
            return self.go(path, cx);
        }
        let caps = crate::plugins::vfs::types::capabilities(plugin, node_type);
        if caps & (CAN_ACTIVATE | CAN_READ) != 0 {
            self.activate_node(path, caps, ACTIVATE_DEFAULT, cx);
        }
    }

    /// The context menu of nodes of a surface: Open (a container also in a new tab), the plugin's entries for
    /// their types, Properties.
    pub(super) fn surface_menu(
        &self,
        plugin: &str,
        nodes: &[(String, String)],
        cx: &mut Context<Self>,
    ) -> Vec<MenuEntry> {
        let entity = cx.entity();
        let paths: Vec<PathBuf> = nodes.iter().map(|(path, _)| PathBuf::from(path)).collect();
        let Some(first) = paths.first().cloned() else { return Vec::new() };
        let container =
            |t: &str| crate::plugins::vfs::types::get(plugin, t).is_some_and(|t| t.flags & NODE_TYPE_CONTAINER != 0);
        let mut out = Vec::new();
        let open = entity.clone();
        let (target, plugin_id, node_type) = (first.clone(), plugin.to_owned(), nodes[0].1.clone());
        let first_container = container(&node_type);
        out.push(MenuEntry::item(Command::get(Cmd::Open).text(), move |_, cx| {
            open.update(cx, |root, cx| {
                root.open_surface_node(&plugin_id, target.clone(), &node_type, first_container, cx);
            });
        }));
        if nodes.len() == 1 && container(&nodes[0].1) {
            let open = entity.clone();
            let target = first.clone();
            out.push(MenuEntry::item(Command::get(Cmd::OpenInNewTab).text(), move |window, cx| {
                open.update(cx, |root, cx| root.side_action(SideAction::GoNewTab(target.clone()), window, cx));
            }));
        }
        let types: Vec<&str> = nodes.iter().map(|(_, t)| t.as_str()).collect();
        let on = super::plugin_glue::Target {
            folder: first.parent().map_or_else(|| first.clone(), Path::to_path_buf),
            selection: paths.clone(),
        };
        let target = crate::plugins::registry::MenuTarget::Nodes { plugin, types: &types };
        let plugin_entries = super::plugin_glue::menu_entries(&cx.weak_entity(), target, Some(on), cx);
        if !plugin_entries.is_empty() {
            out.push(MenuEntry::Separator);
            out.extend(plugin_entries);
        }
        out.push(MenuEntry::Separator);
        out.push(MenuEntry::item(Command::get(Cmd::Properties).text(), move |window, cx| {
            let paths = paths.clone();
            entity.update(cx, |root, cx| root.open_properties(paths, false, window, cx));
        }));
        out
    }

    /// Where the keyboard goes in place of the list while the active tab shows a plugin's view.
    pub(super) fn view_surface_focus(&self, cx: &gpui::App) -> Option<gpui::FocusHandle> {
        let def = self.active_view_surface(cx)?;
        let (view, _) = self.surfaces.views.get(&def.key)?;
        Some(view.read(cx).focus_handle(cx))
    }
}

/// What the self-test reads and does (group `plugins`).
impl Root {
    /// The id of the plugin's view the active tab shows.
    pub fn bench_view_surface(&self, cx: &gpui::App) -> Option<String> {
        self.active_view_surface(cx).map(|d| d.key.id.clone())
    }

    /// Picks the plugin's view `id` (`None`: filemar's) for the active tab.
    pub fn bench_pick_view(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let key = id.and_then(|id| self.view_surface_choices(cx).into_iter().find(|(k, _, _)| k.id == id)).map(|c| c.0);
        self.pick_view_surface(key, window, cx);
    }

    /// The ids of the panes of the navigation pane and the titles of the preview pane's pages that go with the
    /// active list.
    pub fn bench_surface_places(&self, cx: &gpui::App) -> (Vec<String>, Vec<String>) {
        let ids = |place| self.surfaces_of(place, cx).iter().map(|d| d.key.id.clone()).collect();
        (ids(SURFACE_NAVIGATION_PANE), ids(SURFACE_PREVIEW_PANE))
    }

    /// Picks page `index` of the preview pane.
    pub fn bench_pick_page(&mut self, index: usize, cx: &mut Context<Self>) {
        self.pick_preview_page(index, cx);
    }

    /// This window's entity of the surface `id`, once it was shown.
    pub fn bench_surface(&self, id: &str) -> Option<Entity<SurfaceView>> {
        self.surfaces.views.iter().find(|(k, _)| k.id == id).map(|(_, (view, _))| view.clone())
    }
}
