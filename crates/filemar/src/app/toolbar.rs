//! The command bar below the address row. Left: New ▾, cut, copy, paste, rename, delete, Sort ▾, Group by ▾, View ▾
//! and the custom commands marked "Show as a button". Then the filter, which opens in place into a field with the
//! quick filter chips (`filter_field.rs`). Right: the folder view's save button, favorite and hidden-items toggles,
//! the shell button with its menu, and the settings. Every button runs a registry command, so enabled and checked
//! states are the same as in the menus.

use super::Root;
use crate::commands::{Cmd, Command, Menu};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use filemar_core::settings::ViewMode;
use filemar_fs::compare::CompareMode;
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::{FolderPlacement, SortKey};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    ScrollDelta, ScrollWheelEvent, StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored,
    deferred, div, prelude::FluentBuilder as _, px,
};

/// What a button steps through (`tool_cycle.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cycle {
    Sort,
    Group,
    View,
}

const NEW_MENU: &[Option<Cmd>] =
    &[Some(Cmd::NewFolder), Some(Cmd::NewTextDocument), None, Some(Cmd::NewTab), Some(Cmd::NewWindow)];
pub(super) const SORT_MENU: &[Option<Cmd>] = &[
    Some(Cmd::SortDescending(false)),
    Some(Cmd::SortDescending(true)),
    None,
    Some(Cmd::FolderPlacement(FolderPlacement::First)),
    Some(Cmd::FolderPlacement(FolderPlacement::Last)),
    None,
    Some(Cmd::SortBy(SortKey::Name)),
    Some(Cmd::SortBy(SortKey::Modified)),
    Some(Cmd::SortBy(SortKey::Type)),
    Some(Cmd::SortBy(SortKey::Size)),
    Some(Cmd::SortBy(SortKey::Created)),
    Some(Cmd::SortBy(SortKey::Accessed)),
    Some(Cmd::SortBy(SortKey::Changed)),
    Some(Cmd::SortBy(SortKey::Tags)),
    Some(Cmd::SortBy(SortKey::Compare)),
    None,
    Some(Cmd::CalculateFolderSizes),
];
/// The Group by button: the groupings of the menu bar's View → Group by.
pub(super) const GROUP_MENU: &[Option<Cmd>] = &[
    Some(Cmd::GroupBy(GroupBy::None)),
    None,
    Some(Cmd::GroupBy(GroupBy::Type)),
    Some(Cmd::GroupBy(GroupBy::Modified)),
    Some(Cmd::GroupBy(GroupBy::Created)),
    Some(Cmd::GroupBy(GroupBy::Accessed)),
    Some(Cmd::GroupBy(GroupBy::Changed)),
    Some(Cmd::GroupBy(GroupBy::Size)),
    Some(Cmd::GroupBy(GroupBy::Tags)),
];
/// The View button: exactly the start of the menu bar's View menu, whose further entries only the menu has.
pub(super) const VIEW_MENU: &[Option<Cmd>] = &[
    Some(Cmd::View(ViewMode::Details)),
    Some(Cmd::View(ViewMode::List)),
    Some(Cmd::View(ViewMode::Tiles)),
    Some(Cmd::View(ViewMode::MediumIcons)),
    Some(Cmd::View(ViewMode::LargeIcons)),
    Some(Cmd::View(ViewMode::Icicle)),
    Some(Cmd::View(ViewMode::Treemap)),
    Some(Cmd::View(ViewMode::Sunburst)),
    Some(Cmd::View(ViewMode::Timeline)),
    Some(Cmd::View(ViewMode::Calendar)),
    Some(Cmd::View(ViewMode::Metro)),
    Some(Cmd::View(ViewMode::Fsn)),
    Some(Cmd::View(ViewMode::Landscape)),
    Some(Cmd::View(ViewMode::Library)),
    Some(Cmd::View(ViewMode::Fps)),
    Some(Cmd::View(ViewMode::Platformer)),
    None,
    Some(Cmd::HiddenItems),
    Some(Cmd::ShowThumbnails),
    Some(Cmd::AlternatingRows),
    None,
    Some(Cmd::Sidebar),
    Some(Cmd::CommandBar),
    Some(Cmd::StatusBar),
    Some(Cmd::PreviewPane),
    Some(Cmd::ShowShelf),
    Some(Cmd::PinShelf),
    Some(Cmd::SplitView),
    Some(Cmd::FocusOtherHalf),
    Some(Cmd::ShowJobs),
    Some(Cmd::CompareLists),
    Some(Cmd::CompareMode(CompareMode::Fast)),
    Some(Cmd::CompareMode(CompareMode::Content)),
    Some(Cmd::CompareMode(CompareMode::Size)),
    Some(Cmd::CompareIgnoreHour),
    Some(Cmd::CompareSubfolders),
    Some(Cmd::CompareNavigateTogether),
];

/// The toggle buttons on the right (`None`: a divider): id, glyph, command, tooltip.
const TOGGLES: &[Option<(&str, Glyph, Cmd, &str)>] = &[
    Some(("favorite", Glyph::Star, Cmd::ToggleFavorite, tr_mark!("common.add_favorites"))),
    Some(("hidden", Glyph::Eye, Cmd::HiddenItems, tr_mark!("toolbar.show_hidden_items"))),
    None,
    Some(("nav_pane", Glyph::NavPane, Cmd::Sidebar, tr_mark!("common.navigation_pane"))),
    Some(("preview_pane", Glyph::PreviewPane, Cmd::PreviewPane, tr_mark!("common.preview_pane"))),
    Some(("command_bar", Glyph::CommandBar, Cmd::CommandBar, tr_mark!("common.command_bar"))),
    None,
    Some(("shell", Glyph::Terminal, Cmd::ToggleShell, tr_mark!("toolbar.show_hide_shell"))),
];

/// The command bar's drop-down menus: the one open under a button and the wheel stepping through a button's choices.
#[derive(Default)]
pub(super) struct ToolMenu {
    /// The drop-down menu open under a command bar button.
    open: Option<(&'static str, Entity<PopupMenu>, Subscription)>,
    /// Wheel movement over the Sort / View button not yet turned into a step (touchpads scroll in pixels).
    wheel: f32,
}

impl ToolMenu {
    /// Closes the open drop-down.
    pub(super) fn close(&mut self) {
        self.open = None;
    }

    /// Steps the wheel `delta` over a button makes: one per notch, for touchpads one per row height scrolled.
    pub(super) fn wheel_steps(&mut self, delta: ScrollDelta) -> i32 {
        match delta {
            ScrollDelta::Lines(lines) => {
                self.wheel = 0.0;
                -lines.y.signum() as i32
            }
            ScrollDelta::Pixels(_) => {
                self.wheel -= f32::from(delta.pixel_delta(px(m::LIST_ROW_HEIGHT)).y);
                let steps = (self.wheel / m::LIST_ROW_HEIGHT).trunc();
                self.wheel -= steps * m::LIST_ROW_HEIGHT;
                steps as i32
            }
        }
    }
}

/// Which drop-down a button opens.
#[derive(Clone, Copy)]
enum DropDown {
    /// Commands; those of one registry submenu in a row become that submenu, as in the menu bar.
    Commands(&'static [Option<Cmd>]),
    /// Commands as they are, without submenus (the button already names what they choose).
    Flat(&'static [Option<Cmd>]),
    Menu(Menu),
}

impl Root {
    pub(super) fn command_bar(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let compact = window.viewport_size().width < px(m::COMMAND_BAR_COMPACT);
        let label = |text: &'static str| (!compact).then(|| t(text));
        // The left buttons give way to the open filter in narrow windows.
        let mut left = div().flex().min_w_0().overflow_hidden().items_center().gap(px(2.0));
        let new = Item::icon("new", Glyph::New).dropdown().label(label(tr_mark!("common.new")));
        left = left.child(self.drop_down(
            "new",
            new.tooltip(t("toolbar.new_folder_text_document")),
            DropDown::Commands(NEW_MENU),
            None,
            p,
            cx,
        ));
        left = left.child(toolbar::divider(p));
        for (id, glyph, cmd) in [
            ("cut", Glyph::Cut, Cmd::Cut),
            ("copy", Glyph::Copy, Cmd::Copy),
            ("paste", Glyph::Paste, Cmd::Paste),
            ("rename", Glyph::Rename, Cmd::Rename),
            ("delete", Glyph::Delete, Cmd::Delete),
        ] {
            let item = Item::icon(id, glyph).enabled(self.command_enabled(cmd, cx)).tooltip(toolbar::tooltip(
                Command::get(cmd).text(),
                Some(cmd),
                cx,
            ));
            left = left.child(self.run_button(item, cmd, p, cx));
        }
        left = left.child(toolbar::divider(p));
        let sort = Item::icon("sort", Glyph::Sort)
            .dropdown()
            .label(label(tr_mark!("toolbar.sort")))
            .tooltip(t("toolbar.sort_wheel_next"));
        left = left.child(self.drop_down("sort", sort, DropDown::Flat(SORT_MENU), Some(Cycle::Sort), p, cx));
        let group = Item::icon("group", Glyph::Group)
            .dropdown()
            .label(label(tr_mark!("common.group_by")))
            .tooltip(t("toolbar.group_wheel_next"));
        left = left.child(self.drop_down("group", group, DropDown::Flat(GROUP_MENU), Some(Cycle::Group), p, cx));
        let view = Item::icon("view", Glyph::View)
            .dropdown()
            .label(label(tr_mark!("common.view")))
            .tooltip(t("toolbar.view_wheel_next"));
        left = left.child(self.drop_down("view", view, DropDown::Commands(VIEW_MENU), Some(Cycle::View), p, cx));
        for (i, name, program, enabled) in self.custom_buttons(cx) {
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

        let filter = self.filter_section(p, window, cx);
        let mut right = div().flex().flex_none().items_center().gap(px(2.0)).child(toolbar::divider(p));
        for button in TOGGLES {
            let Some((id, glyph, cmd, tip)) = *button else {
                right = right.child(toolbar::divider(p));
                continue;
            };
            if cmd == Cmd::ToggleFavorite {
                right = right.child(self.folder_view_button(p, cx));
            }
            let checked = self.command_checked(cmd, window, cx) == Some(true);
            let item = Item::icon(id, glyph)
                .checked(checked)
                .enabled(self.command_enabled(cmd, cx))
                .tooltip(toolbar::tooltip(t(tip), Some(cmd), cx));
            if cmd == Cmd::ToggleShell {
                // The click took the keyboard from the shell, so Ctrl+`'s "hide when focused" does not apply here.
                right = right.child(toolbar::button(item, p).on_click(cx.listener(|root, _, window, cx| {
                    root.shell_button(window, cx);
                })));
            } else {
                right = right.child(self.run_button(item, cmd, p, cx));
            }
        }
        let mut shell_menu = Item::icon("shell_menu", Glyph::Chevron).tooltip(t("toolbar.shell_menu_new_shell"));
        shell_menu.glyph = None;
        shell_menu.dropdown = true;
        right = right.child(
            self.drop_down("shell_menu", shell_menu, DropDown::Menu(Menu::Shell), None, p, cx)
                .min_w(px(m::TOOL_CHEVRON + 8.0)),
        );
        right = right.child(toolbar::divider(p)).child(self.shelf.button(p, window, cx));
        let gear = Item::icon("settings", Glyph::Gear).tooltip(toolbar::tooltip(
            t("toolbar.settings"),
            Some(Cmd::Settings),
            cx,
        ));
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
            .child(filter)
            .child(right)
    }

    /// The save button left of the favorite star: saves the list's look for the shown folder, which then opens with
    /// it (filled: saved and shown; with a dot: saved, but the list shows another look now); a click on a saved
    /// view that is shown forgets it.
    fn folder_view_button(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        use crate::list::FolderViewState as State;
        let state = self.active_list().map_or(State::Unavailable, |l| l.read(cx).folder_view_state());
        let (glyph, cmd, tip) = match state {
            State::Saved => (Glyph::Save, Cmd::ForgetFolderView, tr_mark!("toolbar.forget_folder_view")),
            State::Changed => (Glyph::SaveChanged, Cmd::SaveFolderView, tr_mark!("toolbar.save_folder_view_changes")),
            State::Unsaved | State::Unavailable => (Glyph::Save, Cmd::SaveFolderView, tr_mark!("cmd.save_folder_view")),
        };
        let item = Item::icon("folder_view", glyph)
            .checked(state == State::Saved)
            .enabled(state != State::Unavailable)
            .tooltip(toolbar::tooltip(t(tip), Some(cmd), cx));
        self.run_button(item, cmd, p, cx)
    }

    /// Custom commands shown as buttons: index, name, program and whether the command applies to the selection.
    fn custom_buttons(&self, cx: &gpui::App) -> Vec<(usize, String, String, bool)> {
        let commands = &Shared::get(cx).settings().custom_commands;
        commands
            .iter()
            .enumerate()
            .filter(|(_, c)| c.on_toolbar && !c.program.trim().is_empty())
            .map(|(i, c)| (i, c.name.clone(), c.program.trim().to_owned(), self.custom_applies(c, cx)))
            .collect()
    }

    pub(super) fn run_button(&self, item: Item, cmd: Cmd, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let enabled = item.enabled;
        toolbar::button(item, p)
            .on_click(cx.listener(move |root, _, window, cx| {
                if enabled {
                    root.run_command(cmd, window, cx);
                }
            }))
            .into_any_element()
    }

    /// A button with a drop-down menu shown right under it; with `cycle` the mouse wheel and Ctrl+click step through
    /// the menu's choices instead (`tool_cycle.rs`).
    fn drop_down(
        &self,
        id: &'static str,
        item: Item,
        menu: DropDown,
        cycle: Option<Cycle>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let open = self.tool_menu.open.as_ref().filter(|(i, _, _)| *i == id).map(|(_, e, _)| e.clone());
        toolbar::button(item, p)
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if let Some(what) = cycle.filter(|_| e.modifiers.control) {
                        root.tool_menu.close();
                        root.cycle(what, !e.modifiers.shift, window, cx);
                    } else if root.tool_menu.open.as_ref().is_some_and(|(i, _, _)| *i == id) {
                        root.tool_menu.close();
                    } else {
                        root.open_tool_menu(id, menu, window, cx);
                    }
                    cx.notify();
                }),
            )
            .when_some(cycle, |d, what| {
                d.on_scroll_wheel(cx.listener(move |root, e: &ScrollWheelEvent, window, cx| {
                    cx.stop_propagation();
                    root.cycle_wheel(what, e, window, cx);
                }))
            })
            .children(open.map(|entity| {
                div()
                    .absolute()
                    .top(px(m::TOOL_BUTTON))
                    .left_0()
                    .child(deferred(anchored().snap_to_window().child(entity)).with_priority(1))
            }))
    }

    /// Entries of a button's command list: with `fold`, commands of one registry submenu in a row become that
    /// submenu, as in the menu bar.
    fn command_list_entries(
        &self,
        cmds: &[Option<Cmd>],
        fold: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuEntry> {
        let cmds: Vec<Option<&Command>> =
            cmds.iter().map(|c| c.map(Command::get)).filter(|c| c.is_none_or(Command::shown)).collect();
        if fold {
            return crate::widgets::menu_fold::fold(&cmds, |c| self.command_entry(c.id, window, cx));
        }
        let entry = |c: Option<&Command>| c.map_or(MenuEntry::Separator, |c| self.command_entry(c.id, window, cx));
        cmds.into_iter().map(entry).collect()
    }

    fn open_tool_menu(&mut self, id: &'static str, menu: DropDown, window: &mut Window, cx: &mut Context<Self>) {
        let entries = match menu {
            DropDown::Menu(menu) => self.menu_entries(menu, window, cx),
            DropDown::Commands(cmds) => self.command_list_entries(cmds, true, window, cx),
            DropDown::Flat(cmds) => self.command_list_entries(cmds, false, window, cx),
        };
        let popup = PopupMenu::open(entries, window, cx);
        let sub = cx.subscribe_in(&popup, window, |root, _, _: &MenuEvent, window, cx| {
            root.tool_menu.close();
            root.focus_list(window, cx);
            cx.notify();
        });
        self.tool_menu.open = Some((id, popup, sub));
    }
}

/// The icon of a custom command's program from the icon cache (`Icons::program_icon`); `None` while it is being
/// made (the window is drawn again) or when there is none.
fn custom_icon(program: &str, window: &Window, cx: &mut Context<Root>) -> Option<crate::icons::Icon> {
    crate::icons::Icons::ensure(cx);
    let px = (m::ICON_SMALL * window.scale_factor()).round() as u32;
    let weak = cx.weak_entity();
    gpui::BorrowAppContext::update_global::<crate::icons::Icons, _>(cx, |icons, _| {
        let icon = icons.program_icon(program, px);
        if icon.is_none() {
            icons.wait_window(weak.entity_id());
        }
        icon
    })
}
