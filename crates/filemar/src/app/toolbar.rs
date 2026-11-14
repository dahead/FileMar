//! The command bar below the address row, laid out like FileMan's toolbar. Left: New ▾, cut, copy, paste, rename,
//! delete, Sort ▾, View ▾ and the custom commands marked "Show as a button". Right: quick filters, favorite and
//! hidden-items toggles, the shell button with its menu, and the settings. Every button runs a registry command, so
//! enabled and checked states are the same as in the menus.

use super::Root;
use crate::commands::{Cmd, Menu};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use filemar_core::i18n::t;
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::ViewMode;
use filemar_core::tr_mark;
use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div, px,
};

const NEW_MENU: &[Option<Cmd>] =
    &[Some(Cmd::NewFolder), Some(Cmd::NewTextDocument), None, Some(Cmd::NewTab), Some(Cmd::NewWindow)];
const SORT_MENU: &[Option<Cmd>] = &[
    Some(Cmd::SortBy(SortKey::Name)),
    Some(Cmd::SortBy(SortKey::Modified)),
    Some(Cmd::SortBy(SortKey::Type)),
    Some(Cmd::SortBy(SortKey::Size)),
    Some(Cmd::SortBy(SortKey::Created)),
    None,
    Some(Cmd::SortDescending(false)),
    Some(Cmd::SortDescending(true)),
    None,
    Some(Cmd::CalculateFolderSizes),
];
const VIEW_MENU: &[Option<Cmd>] = &[
    Some(Cmd::View(ViewMode::Details)),
    Some(Cmd::View(ViewMode::List)),
    Some(Cmd::View(ViewMode::Tiles)),
    Some(Cmd::View(ViewMode::MediumIcons)),
    Some(Cmd::View(ViewMode::LargeIcons)),
    None,
    Some(Cmd::HiddenItems),
    Some(Cmd::ShowThumbnails),
    None,
    Some(Cmd::Sidebar),
    Some(Cmd::CommandBar),
    Some(Cmd::StatusBar),
    Some(Cmd::PreviewPane),
    Some(Cmd::SecondList),
];

/// The toggle buttons on the right (`None`: a divider): id, glyph, command, tooltip.
const TOGGLES: &[Option<(&str, Glyph, Cmd, &str)>] = &[
    Some(("favorite", Glyph::Star, Cmd::ToggleFavorite, tr_mark!("Add to favorites"))),
    Some(("hidden", Glyph::Eye, Cmd::HiddenItems, tr_mark!("Show hidden items"))),
    None,
    Some(("nav_pane", Glyph::NavPane, Cmd::Sidebar, tr_mark!("Navigation pane"))),
    Some(("preview_pane", Glyph::PreviewPane, Cmd::PreviewPane, tr_mark!("Preview pane"))),
    Some(("command_bar", Glyph::CommandBar, Cmd::CommandBar, tr_mark!("Command bar"))),
    None,
    Some(("shell", Glyph::Terminal, Cmd::ToggleShell, tr_mark!("Show or hide the shell"))),
];

/// The drop-down menu open under a command bar button.
pub type ToolMenu = Option<(&'static str, Entity<PopupMenu>, Subscription)>;

/// Which drop-down a button opens.
#[derive(Clone)]
pub(super) enum DropDown {
    Commands(&'static [Option<Cmd>]),
    Menu(Menu),
    /// A plugin's button: its plugin and menu.
    Plugin(String, String),
}

/// The id of a plugin button's drop-down in [`ToolMenu`]: one per button (leaked once, so it can be `'static`).
pub(super) fn plugin_menu_id(plugin: &str, button: &str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};
    static IDS: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);
    let key = format!("plugin-menu-{plugin}-{button}");
    let mut ids = IDS.lock().unwrap_or_else(PoisonError::into_inner);
    let ids = ids.get_or_insert_with(HashMap::new);
    if let Some(id) = ids.get(&key) {
        return id;
    }
    let id: &'static str = Box::leak(key.clone().into_boxed_str());
    ids.insert(key, id);
    id
}

impl Root {
    pub(super) fn command_bar(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = window.viewport_size().width < px(m::COMMAND_BAR_COMPACT);
        let label = |text: &'static str| (!compact).then(|| t(text));
        let level = self.level_offers(cx).is_some();
        // What a plugin's level does not offer is left out (decided before `cx` is lent to the buttons).
        let (edits, sorts, views, filters, toggles) = {
            let app: &gpui::App = cx;
            let shown = |cmd: Cmd| self.command_shown(cmd, app);
            let any_shown = |cmds: &[Option<Cmd>]| cmds.iter().flatten().any(|&c| shown(c));
            let edits: Vec<(&str, Glyph, Cmd)> = [
                ("cut", Glyph::Cut, Cmd::Cut),
                ("copy", Glyph::Copy, Cmd::Copy),
                ("paste", Glyph::Paste, Cmd::Paste),
                ("rename", Glyph::Rename, Cmd::Rename),
                ("delete", Glyph::Delete, Cmd::Delete),
            ]
            .into_iter()
            .filter(|(_, _, cmd)| shown(*cmd))
            .collect();
            let sorts = any_shown(SORT_MENU) || !super::plugin_order_menu::sort_entries(self, app).is_empty();
            let toggles: Vec<bool> = TOGGLES.iter().map(|b| b.is_some_and(|(_, _, cmd, _)| shown(cmd))).collect();
            (edits, sorts, any_shown(VIEW_MENU), shown(Cmd::Filter), toggles)
        };
        let mut left = div().flex().flex_1().min_w_0().overflow_hidden().items_center().gap(px(2.0));
        let new = Item::icon("new", Glyph::New).dropdown().label(label(tr_mark!("New")));
        left = left.child(self.drop_down(
            "new",
            new.tooltip(t("New: folder, text document, tab, window")),
            DropDown::Commands(NEW_MENU),
            p,
            cx,
        ));
        if !edits.is_empty() {
            left = left.child(toolbar::divider(p));
        }
        for (id, glyph, cmd) in edits {
            let item = Item::icon(id, glyph)
                .enabled(self.command_enabled(cmd, cx))
                .tooltip(toolbar::tooltip(&self.command_text(cmd, cx), Some(cmd)));
            left = left.child(self.run_button(item, cmd, p, cx));
        }
        if sorts || views {
            left = left.child(toolbar::divider(p));
        }
        if sorts {
            let sort = Item::icon("sort", Glyph::Sort).dropdown().label(label(tr_mark!("Sort"))).tooltip(t("Sort"));
            left = left.child(self.drop_down("sort", sort, DropDown::Commands(SORT_MENU), p, cx));
        }
        if views {
            let view = Item::icon("view", Glyph::View)
                .dropdown()
                .label(label(tr_mark!("View")))
                .tooltip(t("View (Ctrl+mouse wheel)"));
            left = left.child(self.drop_down("view", view, DropDown::Commands(VIEW_MENU), p, cx));
        }
        // The user's programs run on real paths: not in a plugin's level.
        let custom = if level { Vec::new() } else { self.custom_buttons(cx) };
        for (i, name, program, enabled) in custom {
            let mut item = Item::icon(("custom", i), Glyph::New).tooltip(name.clone()).enabled(enabled);
            item.glyph = None;
            // The program's icon; its name when there is none.
            match custom_icon(&program, window, cx) {
                Some(icon) => {
                    let opacity = if enabled { 1.0 } else { 0.45 };
                    item.image =
                        Some(gpui::img(icon.image).size(px(m::ICON_SMALL)).opacity(opacity).into_any_element());
                }
                None => item.label = Some(name.into()),
            }
            left = left.child(toolbar::button(item, p).on_click(cx.listener(move |root, _, _, cx| {
                if enabled {
                    root.run_custom_command(i, cx);
                }
            })));
        }
        left = left.children(self.plugin_command_buttons(p, window, cx));

        let mut right = div().flex().flex_none().items_center().gap(px(2.0));
        if filters {
            let filtered = self.tabs.active_list().is_some_and(|l| !l.read(cx).find().quick.is_empty());
            let quick = Item::icon("quick_filters", Glyph::Filter)
                .dropdown()
                .checked(self.find.bar_pinned || filtered)
                .tooltip(t("Quick filters: size, date, type"));
            right = right.child(toolbar::button(quick, p).on_click(cx.listener(|root, _, window, cx| {
                root.toggle_quick_filters(window, cx);
            })));
            right = right.child(toolbar::divider(p));
        }
        // A divider only between two groups that show a button.
        let mut divider = false;
        for (button, shown) in TOGGLES.iter().zip(toggles) {
            let Some((id, glyph, cmd, tip)) = *button else {
                divider = true;
                continue;
            };
            if !shown {
                continue;
            }
            if std::mem::take(&mut divider) {
                right = right.child(toolbar::divider(p));
            }
            let checked = self.command_checked(cmd, window, cx) == Some(true);
            let item = Item::icon(id, glyph)
                .checked(checked)
                .enabled(self.command_enabled(cmd, cx))
                .tooltip(toolbar::tooltip(t(tip), Some(cmd)));
            if cmd == Cmd::ToggleShell {
                // The click took the keyboard from the shell, so Ctrl+`'s "hide when focused" does not apply here.
                right = right.child(toolbar::button(item, p).on_click(cx.listener(|root, _, window, cx| {
                    root.shell_button(window, cx);
                })));
            } else {
                right = right.child(self.run_button(item, cmd, p, cx));
            }
        }
        let mut shell_menu =
            Item::icon("shell_menu", Glyph::Chevron).tooltip(t("Shell menu: open a shell, as a tab, default shell"));
        shell_menu.glyph = None;
        shell_menu.dropdown = true;
        right = right.child(
            self.drop_down("shell_menu", shell_menu, DropDown::Menu(Menu::Shell), p, cx)
                .min_w(px(m::TOOL_CHEVRON + 8.0)),
        );
        let gear = Item::icon("settings", Glyph::Gear).tooltip(toolbar::tooltip(t("Settings"), Some(Cmd::Settings)));
        right = right.child(self.run_button(gear, Cmd::Settings, p, cx));

        div()
            .flex()
            .flex_none()
            // Across the window: as a cached part the bar is laid out as a root and took only its content's width,
            // so the right group followed the left one instead of the window's right edge.
            .w_full()
            .items_center()
            .h(px(m::COMMAND_BAR_HEIGHT))
            .px(px(6.0))
            .gap(px(8.0))
            .bg(p.layer)
            .child(left)
            .child(right)
    }

    /// Custom commands shown as buttons: index, name, program and whether the command applies to the selection.
    fn custom_buttons(&self, cx: &gpui::App) -> Vec<(usize, String, String, bool)> {
        let commands = &Shared::get(cx).settings.custom_commands;
        commands
            .iter()
            .enumerate()
            .filter(|(_, c)| c.on_toolbar && !c.program.trim().is_empty())
            .map(|(i, c)| (i, c.name.clone(), c.program.trim().to_owned(), self.custom_applies(c, cx)))
            .collect()
    }

    fn run_button(&self, item: Item, cmd: Cmd, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let enabled = item.enabled;
        toolbar::button(item, p)
            .on_click(cx.listener(move |root, _, window, cx| {
                if enabled {
                    root.run_command(cmd, window, cx);
                }
            }))
            .into_any_element()
    }

    /// A button with a drop-down menu shown right under it.
    pub(super) fn drop_down(
        &self,
        id: &'static str,
        item: Item,
        menu: DropDown,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let open = self.tool_menu.as_ref().filter(|(i, _, _)| *i == id).map(|(_, e, _)| e.clone());
        toolbar::button(item, p)
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, _, window, cx| {
                    cx.stop_propagation();
                    if root.tool_menu.as_ref().is_some_and(|(i, _, _)| *i == id) {
                        root.tool_menu = None;
                    } else {
                        root.open_tool_menu(id, menu.clone(), window, cx);
                    }
                    cx.notify();
                }),
            )
            .children(open.map(|entity| {
                div()
                    .absolute()
                    .top(px(m::TOOL_BUTTON))
                    .left_0()
                    .child(deferred(anchored().snap_to_window().child(entity)).with_priority(1))
            }))
    }

    fn open_tool_menu(&mut self, id: &'static str, menu: DropDown, window: &mut Window, cx: &mut Context<Self>) {
        let mut entries: Vec<MenuEntry> = match menu {
            DropDown::Menu(menu) => self.menu_entries(menu, window, cx),
            DropDown::Commands(cmds) => {
                let shown: Vec<Option<Cmd>> =
                    cmds.iter().copied().filter(|c| c.is_none_or(|c| self.command_shown(c, cx))).collect();
                let entries = shown.into_iter().map(|c| match c {
                    Some(cmd) => self.command_entry(cmd, window, cx),
                    None => MenuEntry::Separator,
                });
                tidy(entries.collect())
            }
            DropDown::Plugin(plugin, menu) => {
                super::plugin_glue::dropdown_entries(&cx.weak_entity(), &plugin, &menu, cx)
            }
        };
        // In a plugin's container "New" starts with the node types that can be created there.
        if id == "new" {
            let mut nodes = self.new_node_entries(&cx.entity(), cx);
            if !nodes.is_empty() {
                nodes.push(MenuEntry::Separator);
                entries.splice(0..0, nodes);
            }
        }
        // The plugins' sortable columns follow the built-in sort keys.
        if id == "sort" {
            let plugins = super::plugin_order_menu::sort_entries(self, cx);
            let at = entries.iter().position(|e| matches!(e, MenuEntry::Separator)).unwrap_or(entries.len());
            if !plugins.is_empty() {
                entries.splice(at..at, std::iter::once(MenuEntry::Separator).chain(plugins));
            }
        }
        // The plugins' views that go with the list follow filemar's (API 0.9).
        if id == "view" {
            let views = self.view_surface_entries(cx);
            // filemar's views the list offers come first (in a plugin's level maybe none).
            let at = VIEW_MENU.iter().take(5).flatten().filter(|&&c| self.command_shown(c, cx)).count();
            if !views.is_empty() {
                let lead = (at > 0).then_some(MenuEntry::Separator);
                let tail = (at == 0 && !entries.is_empty()).then_some(MenuEntry::Separator);
                entries.splice(at..at, lead.into_iter().chain(views).chain(tail));
            }
        }
        // The plugins' toolbars sit below the command bar: View ▾ shows and hides them too.
        if id == "view"
            && let Some(toolbars) = super::plugin_ui::toolbars_menu(cx)
        {
            entries.extend([MenuEntry::Separator, toolbars]);
        }
        let popup = PopupMenu::open(entries, window, cx);
        let sub = cx.subscribe_in(&popup, window, |root, _, _: &MenuEvent, window, cx| {
            root.tool_menu = None;
            root.focus_list(window, cx);
            cx.notify();
        });
        self.tool_menu = Some((id, popup, sub));
    }
}

/// `entries` without separators at the ends or next to each other (the commands between them are hidden).
fn tidy(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    for e in entries {
        let separator = matches!(e, MenuEntry::Separator);
        if separator && out.last().is_none_or(|l| matches!(l, MenuEntry::Separator)) {
            continue;
        }
        out.push(e);
    }
    if out.last().is_some_and(|l| matches!(l, MenuEntry::Separator)) {
        out.pop();
    }
    out
}

/// The icon of a custom command's program from the icon cache (`Platform::program_icon`); `None` while it is being
/// made (the window is drawn again) or when there is none.
fn custom_icon(program: &str, window: &Window, cx: &mut Context<Root>) -> Option<crate::icons::Icon> {
    crate::icons::Icons::ensure(cx);
    let px = (m::ICON_SMALL * window.scale_factor()).round() as u32;
    let weak = cx.weak_entity();
    gpui::BorrowAppContext::update_global::<crate::icons::Icons, _>(cx, |icons, _| {
        let icon = icons.program_icon(program, px);
        if icon.is_none() {
            icons.wait_window(weak);
        }
        icon
    })
}
