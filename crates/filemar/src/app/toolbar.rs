//! The command bar below the address row. Left: New ▾, cut, copy, paste, rename, delete, Sort ▾, Group by ▾, View ▾
//! and the custom commands marked "Show as a button". Then the filter, which opens in place into a field with the
//! quick filter chips. Right: the folder view's save button, favorite and hidden-items toggles,
//! the shell button with its menu, and the settings. Every button runs a registry command, so enabled and checked
//! states are the same as in the menus.

use super::Root;
use super::command_state::CommandStates;
use super::item_actions;
use super::menus;
use super::menus::Menus;
use super::part::{MenuRequest, WinCx, WinRead, WindowRequest};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::command_menu::MenuSlot::{self, Command as Run, Separator};
use crate::commands::{Cmd, Command, Menu};
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use filemar_core::custom_commands::CustomCommandId;
use filemar_core::step::Step;
use filemar_fs::compare::CompareMode;
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::{FolderPlacement, SortDirection, SortKey};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    ParentElement as _, ScrollDelta, ScrollWheelEvent, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, anchored, deferred, div, prelude::FluentBuilder as _, px,
};
use std::sync::LazyLock;

/// What a button steps through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cycle {
    Sort,
    Group,
    View,
}

const NEW_MENU: &[MenuSlot<Cmd>] =
    &[Run(Cmd::NewFolder), Run(Cmd::NewTextDocument), Separator, Run(Cmd::NewTab), Run(Cmd::NewWindow)];
pub(super) const SORT_MENU: &[MenuSlot<Cmd>] = &[
    Run(Cmd::SortDirection(SortDirection::Ascending)),
    Run(Cmd::SortDirection(SortDirection::Descending)),
    Separator,
    Run(Cmd::FolderPlacement(FolderPlacement::First)),
    Run(Cmd::FolderPlacement(FolderPlacement::Last)),
    Separator,
    Run(Cmd::SortBy(SortKey::Name)),
    Run(Cmd::SortBy(SortKey::Modified)),
    Run(Cmd::SortBy(SortKey::Type)),
    Run(Cmd::SortBy(SortKey::Size)),
    Run(Cmd::SortBy(SortKey::Created)),
    Run(Cmd::SortBy(SortKey::Accessed)),
    Run(Cmd::SortBy(SortKey::Changed)),
    Run(Cmd::SortBy(SortKey::Tags)),
    Run(Cmd::SortBy(SortKey::Compare)),
    Separator,
    Run(Cmd::CalculateFolderSizes),
];
/// The Group by button: the groupings of the menu bar's View → Group by.
pub(super) const GROUP_MENU: &[MenuSlot<Cmd>] = &[
    Run(Cmd::GroupBy(GroupBy::None)),
    Separator,
    Run(Cmd::GroupBy(GroupBy::Type)),
    Run(Cmd::GroupBy(GroupBy::Modified)),
    Run(Cmd::GroupBy(GroupBy::Created)),
    Run(Cmd::GroupBy(GroupBy::Accessed)),
    Run(Cmd::GroupBy(GroupBy::Changed)),
    Run(Cmd::GroupBy(GroupBy::Size)),
    Run(Cmd::GroupBy(GroupBy::Tags)),
];
/// The View button: exactly the start of the menu bar's View menu (the views' modes from the registry, then
/// [`VIEW_MENU_REST`]), whose further entries only the menu has.
pub(super) static VIEW_MENU: LazyLock<Vec<MenuSlot<Cmd>>> = LazyLock::new(|| {
    let modes = crate::app::views::registry().modes().map(|m| Run(Cmd::View(m.mode)));
    modes.chain(VIEW_MENU_REST.iter().copied()).collect()
});
/// The View button after the views' modes.
const VIEW_MENU_REST: &[MenuSlot<Cmd>] = &[
    Separator,
    Run(Cmd::HiddenItems),
    Run(Cmd::ShowThumbnails),
    Run(Cmd::AlternatingRows),
    Separator,
    Run(Cmd::Sidebar),
    Run(Cmd::CommandBar),
    Run(Cmd::StatusBar),
    Run(Cmd::PreviewPane),
    Run(Cmd::ShowShelf),
    Run(Cmd::PinShelf),
    Run(Cmd::SplitView),
    Run(Cmd::FocusOtherHalf),
    Run(Cmd::ShowJobs),
    Run(Cmd::CompareLists),
    Run(Cmd::CompareMode(CompareMode::Fast)),
    Run(Cmd::CompareMode(CompareMode::Content)),
    Run(Cmd::CompareMode(CompareMode::Size)),
    Run(Cmd::CompareIgnoreHour),
    Run(Cmd::CompareSubfolders),
    Run(Cmd::CompareNavigateTogether),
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
pub(super) enum DropDown {
    /// Commands; those of one submenu in a row become that submenu, as in the menu bar.
    Commands(&'static [MenuSlot<Cmd>]),
    /// Commands as they are, without submenus (the button already names what they choose).
    Flat(&'static [MenuSlot<Cmd>]),
    Menu(Menu),
}

/// What the command bar shows of other parts: the filter with its chips and the shelf's button.
pub(super) struct CommandBarInputs {
    pub(super) filter: AnyElement,
    pub(super) shelf: AnyElement,
}

impl Menus {
    /// The command bar; its buttons' states come from `states`.
    pub(super) fn command_bar(
        &self,
        p: &'static Palette,
        inputs: CommandBarInputs,
        states: &CommandStates<'_>,
        window: &Window,
        cx: &mut Context<Root>,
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
            let item = Item::icon(id, glyph).enabled(states.enabled(cmd, cx)).tooltip(Command::get(cmd).tooltip(cx));
            left = left.child(run_button(item, cmd, p, cx));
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
        left = left.child(self.drop_down("view", view, DropDown::Commands(&VIEW_MENU), Some(Cycle::View), p, cx));
        for (id, name, program, enabled) in custom_buttons(states.read(), cx) {
            let mut item = Item::icon(("custom", id.get()), Glyph::New).tooltip(name.clone()).enabled(enabled);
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
            left = left.child(toolbar::button(item, p).on_click(cx.listener(move |root, _, window, cx| {
                if enabled {
                    root.with_part(item_actions::at, window, cx, |_, wcx| item_actions::run_custom_command(id, wcx));
                }
            })));
        }

        let mut right = div().flex().flex_none().items_center().gap(px(2.0)).child(toolbar::divider(p));
        for button in TOGGLES {
            let Some((id, glyph, cmd, tip)) = *button else {
                right = right.child(toolbar::divider(p));
                continue;
            };
            if cmd == Cmd::ToggleFavorite {
                right = right.child(folder_view_button(states.read(), p, cx));
            }
            let checked = states.checked(cmd, cx) == Some(true);
            let item = Item::icon(id, glyph)
                .checked(checked)
                .enabled(states.enabled(cmd, cx))
                .tooltip(Command::get(cmd).tooltip_as(t(tip), cx));
            if cmd == Cmd::ToggleShell {
                // The click took the keyboard from the shell, so Ctrl+`'s "hide when focused" does not apply here.
                right = right.child(toolbar::button(item, p).on_click(cx.listener(|root, _, window, cx| {
                    root.with_part(workspace::at, window, cx, |w, wcx| w.shells().shell_button(wcx));
                })));
            } else {
                right = right.child(run_button(item, cmd, p, cx));
            }
        }
        let mut shell_menu = Item::icon("shell_menu", Glyph::Chevron).tooltip(t("toolbar.shell_menu_new_shell"));
        shell_menu.glyph = None;
        shell_menu.dropdown = true;
        right = right.child(
            self.drop_down("shell_menu", shell_menu, DropDown::Menu(Menu::Shell), None, p, cx)
                .min_w(px(m::TOOL_CHEVRON + 8.0)),
        );
        right = right.child(toolbar::divider(p)).child(inputs.shelf);
        let gear = Item::icon("settings", Glyph::Gear)
            .tooltip(Command::get(Cmd::Settings).tooltip_as(t("toolbar.settings"), cx));
        right = right.child(run_button(gear, Cmd::Settings, p, cx));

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
            .child(inputs.filter)
            .child(right)
    }

    /// A button with a drop-down menu shown right under it; with `cycle` the mouse wheel and Ctrl+click step through
    /// the menu's choices instead.
    fn drop_down(
        &self,
        id: &'static str,
        item: Item,
        menu: DropDown,
        cycle: Option<Cycle>,
        p: &Palette,
        cx: &mut Context<Root>,
    ) -> gpui::Stateful<gpui::Div> {
        let open = self.tools().open.as_ref().filter(|(i, _, _)| *i == id).map(|(_, e, _)| e.clone());
        toolbar::button(item, p)
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    let modifiers = e.modifiers;
                    root.with_part(menus::at, window, cx, |m, wcx| m.tool_pressed(id, menu, cycle, modifiers, wcx));
                }),
            )
            .when_some(cycle, |d, what| {
                d.on_scroll_wheel(cx.listener(move |root, e: &ScrollWheelEvent, window, cx| {
                    let delta = e.delta;
                    root.with_part(menus::at, window, cx, |m, wcx| m.tool_wheel(what, delta, wcx));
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

    /// A press on button `id`: with `cycle` and Ctrl a step through its choices (Shift: back), else its drop-down
    /// opens or closes.
    fn tool_pressed(
        &mut self,
        id: &'static str,
        menu: DropDown,
        cycle: Option<Cycle>,
        modifiers: Modifiers,
        wcx: &mut WinCx<'_, '_>,
    ) {
        wcx.cx.stop_propagation();
        if let Some(what) = cycle.filter(|_| modifiers.control) {
            self.tools_mut().close();
            wcx.request(WindowRequest::Cycle(what, if modifiers.shift { Step::Previous } else { Step::Next }));
        } else if self.tools().open.as_ref().is_some_and(|(i, _, _)| *i == id) {
            self.tools_mut().close();
        } else {
            wcx.request(WindowRequest::Menu(MenuRequest::Tool(id, menu)));
        }
        wcx.request(WindowRequest::Notify);
    }

    /// The mouse wheel over the button of `what`: one step per notch (touchpads: per row height scrolled).
    fn tool_wheel(&mut self, what: Cycle, delta: ScrollDelta, wcx: &mut WinCx<'_, '_>) {
        wcx.cx.stop_propagation();
        let steps = self.tools_mut().wheel_steps(delta);
        for _ in 0..steps.unsigned_abs() {
            wcx.request(WindowRequest::Cycle(what, if steps > 0 { Step::Next } else { Step::Previous }));
        }
    }

    /// Opens button `id`'s drop-down with `entries` (the window built them, [`drop_down_entries`]).
    pub(super) fn open_tool(&mut self, id: &'static str, entries: Vec<MenuEntry>, wcx: &mut WinCx<'_, '_>) {
        let popup = PopupMenu::open(entries, wcx.window, wcx.cx);
        let sub = wcx.cx.subscribe_in(&popup, wcx.window, |root, _, _: &MenuEvent, window, cx| {
            root.with_part(menus::at, window, cx, Menus::tool_closed);
        });
        self.tools_mut().open = Some((id, popup, sub));
    }

    /// The drop-down closed: the list takes the keyboard back.
    fn tool_closed(&mut self, wcx: &mut WinCx<'_, '_>) {
        self.tools_mut().close();
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }
}

/// The save button left of the favorite star: saves the list's look for the shown folder, which then opens with it
/// (filled: saved and shown; with a dot: saved, but the list shows another look now); a click on a saved view that is
/// shown forgets it.
fn folder_view_button(read: WinRead<'_>, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
    use crate::list::FolderViewState as State;
    let state = read.active_list().map_or(State::Unavailable, |l| l.read(cx).folder_view_state());
    let (glyph, cmd, tip) = match state {
        State::Saved => (Glyph::Save, Cmd::ForgetFolderView, tr_mark!("toolbar.forget_folder_view")),
        State::Changed => (Glyph::SaveChanged, Cmd::SaveFolderView, tr_mark!("toolbar.save_folder_view_changes")),
        State::Unsaved | State::Unavailable => (Glyph::Save, Cmd::SaveFolderView, tr_mark!("cmd.save_folder_view")),
    };
    let item = Item::icon("folder_view", glyph)
        .checked(state == State::Saved)
        .enabled(state != State::Unavailable)
        .tooltip(Command::get(cmd).tooltip_as(t(tip), cx));
    run_button(item, cmd, p, cx)
}

/// Custom commands shown as buttons: index, name, program and whether the command applies to the selection.
fn custom_buttons(read: WinRead<'_>, cx: &gpui::App) -> Vec<(CustomCommandId, String, String, bool)> {
    let commands = &SettingsStore::read(cx).tools.custom_commands;
    filemar_core::custom_commands::ready(commands)
        .filter(|c| c.on_toolbar)
        .filter_map(|c| {
            let program = c.call.program.as_ref()?.to_string();
            Some((c.id, c.name.clone(), program, super::item_actions::custom_applies(read, c, cx)))
        })
        .collect()
}

/// A button that runs `cmd` (while `item` is enabled).
pub(super) fn run_button(item: Item, cmd: Cmd, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
    let enabled = item.enabled;
    toolbar::button(item, p)
        .on_click(cx.listener(move |root, _, window, cx| {
            if enabled {
                root.run_command(cmd, window, cx);
            }
        }))
        .into_any_element()
}

/// The entries of a button's drop-down.
pub(super) fn drop_down_entries(menu: DropDown, states: &CommandStates<'_>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let cmds = match menu {
        DropDown::Menu(menu) => return super::menu_bar::menu_entries(menu, states, cx),
        DropDown::Commands(cmds) | DropDown::Flat(cmds) => cmds,
    };
    // Commands of one submenu in a row become that submenu, as in the menu bar (not for `Flat`).
    let slots: Vec<MenuSlot<&Command>> = cmds
        .iter()
        .map(|slot| match *slot {
            Run(cmd) => Run(Command::get(cmd)),
            Separator => Separator,
        })
        .filter(|slot| slot.command().is_none_or(|c| c.shown()))
        .collect();
    if matches!(menu, DropDown::Commands(_)) {
        return crate::command_menu::fold(&slots, |c| states.entry(c.id, cx));
    }
    slots
        .into_iter()
        .map(|slot| match slot {
            Run(c) => states.entry(c.id, cx),
            Separator => MenuEntry::Separator,
        })
        .collect()
}

/// The icon of a custom command's program from the icon cache (`Icons::program_icon`); `None` while it is being
/// made (the window is drawn again) or when there is none.
fn custom_icon(program: &str, window: &Window, cx: &mut Context<Root>) -> Option<crate::icons::Icon> {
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
