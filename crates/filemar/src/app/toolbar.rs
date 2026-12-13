//! The command bar below the address row: a row of groups ([`ToolbarGroup`]) with a divider between two of them;
//! the user shows and hides each group.
//! The groups before the filter stand at the left edge (New ▾, cut to delete, Sort ▾ / Group by ▾ / View ▾, the zoom
//! buttons, the custom commands marked "Show as a button"), the filter opens in place into a field with the quick
//! filter chips and takes the free width, and the groups after it stand at the right edge (the folder's view,
//! favorite and hidden items; the panes' toggles; the shell button with its menu; shelf and settings). Every button
//! runs a registry command, so enabled and checked states are the same as in the menus. A hidden filter leaves its
//! gap: the groups after its place stay at the right edge.

use super::Root;
use super::command_state::CommandStates;
use super::item_actions;
use super::menus;
use super::menus::Menus;
use super::part::{MenuRequest, WinCx, WinRead, WindowRequest};
use super::toolbar_groups::{self, ToolbarCommand, ToolbarContent, ToolbarItem};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::command_menu::MenuSlot::{self, Command as Run, Separator};
use crate::commands::{Cmd, Command, Menu};
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use filemar_core::custom_commands::CustomCommandId;
use filemar_core::navigation::Visibility;
use filemar_core::step::Step;
use filemar_core::toolbar::ToolbarGroup;
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_fs::compare::CompareMode;
use filemar_fs::listing::GroupBy;
use filemar_i18n::tr_mark;
use filemar_i18n::{t, tf};
use filemar_ui_base::theme::{Palette, metrics as m};
use filemar_view::registry::ModeIcon;
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton, MouseDownEvent,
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
/// The View button: exactly the start of the menu bar's View menu (the views' modes from the registry,
/// [`VIEW_MENU_PANES`], the command bar's groups, then [`VIEW_MENU_REST`]), whose further entries only the menu has.
pub(super) static VIEW_MENU: LazyLock<Vec<MenuSlot<Cmd>>> = LazyLock::new(|| {
    let modes = crate::app::views::registry().modes().map(|m| Run(Cmd::View(m.mode)));
    let groups = ToolbarGroup::ALL.map(|group| Run(Cmd::ToolbarGroup(group)));
    modes.chain(VIEW_MENU_PANES.iter().copied()).chain(groups).chain(VIEW_MENU_REST.iter().copied()).collect()
});
/// The View button after the views' modes, up to the command bar's groups.
const VIEW_MENU_PANES: &[MenuSlot<Cmd>] = &[
    Separator,
    Run(Cmd::HiddenItems),
    Run(Cmd::ShowThumbnails),
    Run(Cmd::ThumbnailsAhead),
    Run(Cmd::AlternatingRows),
    Separator,
    Run(Cmd::Sidebar),
    Run(Cmd::CommandBar),
    Run(Cmd::StatusBar),
    Run(Cmd::PreviewPane),
    Run(Cmd::ShowShelf),
    Run(Cmd::PinShelf),
];
/// The View button after the command bar's groups.
const VIEW_MENU_REST: &[MenuSlot<Cmd>] = &[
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

/// A command bar button with a drop-down menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToolButton {
    New,
    Sort,
    Group,
    View,
    /// The arrow right of the shell button.
    ShellMenu,
}

impl ToolButton {
    /// The button's element id.
    fn id(self) -> &'static str {
        match self {
            ToolButton::New => "new",
            ToolButton::Sort => "sort",
            ToolButton::Group => "group",
            ToolButton::View => "view",
            ToolButton::ShellMenu => "shell_menu",
        }
    }

    /// What the button shows: icon, label (not in a compact bar), drop-down arrow and tooltip; Sort and Group by
    /// stand out while their choice is in effect and View shows the icon of the list's mode.
    fn item(self, look: ButtonLook) -> Item {
        let (glyph, label, tip) = match self {
            ToolButton::New => {
                (Some(Glyph::New), Some(tr_mark!("common.new")), tr_mark!("toolbar.new_folder_text_document"))
            }
            ToolButton::Sort => {
                (Some(Glyph::Sort), Some(tr_mark!("toolbar.sort")), tr_mark!("toolbar.sort_wheel_next"))
            }
            ToolButton::Group => {
                (Some(Glyph::Group), Some(tr_mark!("common.group_by")), tr_mark!("toolbar.group_wheel_next"))
            }
            ToolButton::View => (Some(Glyph::View), Some(tr_mark!("common.view")), tr_mark!("toolbar.view_wheel_next")),
            ToolButton::ShellMenu => (None, None, tr_mark!("toolbar.shell_menu_new_shell")),
        };
        let item = match glyph {
            Some(glyph) => Item::icon(self.id(), glyph),
            None => Item::plain(self.id()),
        };
        let item = match self {
            ToolButton::Sort => item.active(look.list.sorted),
            ToolButton::Group => item.active(look.list.grouped),
            ToolButton::View => match look.list.mode_icon {
                Some(icon) => item.mode_icon(icon),
                None => item,
            },
            ToolButton::New | ToolButton::ShellMenu => item,
        };
        item.dropdown().label(label.filter(|_| !look.compact).map(t)).tooltip(t(tip))
    }

    /// The least width of a button that is its drop-down arrow alone.
    fn min_width(self) -> Option<f32> {
        match self {
            ToolButton::ShellMenu => Some(m::TOOL_CHEVRON + 8.0),
            ToolButton::New | ToolButton::Sort | ToolButton::Group | ToolButton::View => None,
        }
    }

    /// The drop-down the button opens.
    pub(super) fn menu(self) -> DropDown {
        match self {
            ToolButton::New => DropDown::Commands(NEW_MENU),
            ToolButton::Sort => DropDown::Sort,
            ToolButton::Group => DropDown::Flat(GROUP_MENU),
            ToolButton::View => DropDown::Commands(&VIEW_MENU),
            ToolButton::ShellMenu => DropDown::Menu(Menu::Shell),
        }
    }

    /// What the mouse wheel and Ctrl+click over the button step through.
    fn cycle(self) -> Option<Cycle> {
        match self {
            ToolButton::Sort => Some(Cycle::Sort),
            ToolButton::Group => Some(Cycle::Group),
            ToolButton::View => Some(Cycle::View),
            ToolButton::New | ToolButton::ShellMenu => None,
        }
    }
}

/// What of the active list's look the command bar's menu buttons tell.
#[derive(Clone, Copy)]
struct ListLook {
    /// Sorted another way than a list starts with (the sort order of the settings, by name ascending unless the
    /// user chose another).
    sorted: bool,
    /// Grouped at all.
    grouped: bool,
    /// The icon of the list's view mode; `None` without a list.
    mode_icon: Option<ModeIcon>,
}

impl ListLook {
    fn of(read: WinRead<'_>, cx: &App) -> Self {
        let list = read.active_list();
        ListLook {
            sorted: super::active_list::sort_of(list.as_ref(), cx) != SettingsStore::read(cx).list.sort,
            grouped: super::active_list::group_by_of(list.as_ref(), cx) != GroupBy::None,
            mode_icon: list.and_then(|l| crate::app::views::registry().icon_of(l.read(cx).mode())),
        }
    }
}

/// How the command bar's buttons show now.
#[derive(Clone, Copy)]
struct ButtonLook {
    /// A narrow window: the buttons show no labels.
    compact: bool,
    list: ListLook,
}

/// The drop-down open under a command bar button.
struct OpenTool {
    button: ToolButton,
    popup: Entity<PopupMenu>,
    _closed: Subscription,
}

/// A custom command shown as a button.
struct CustomButton {
    id: CustomCommandId,
    name: String,
    program: String,
    /// The command applies to the selection.
    applies: bool,
}

/// The command bar's drop-down menus: the one open under a button and the wheel stepping through a button's choices.
#[derive(Default)]
pub(super) struct ToolMenu {
    open: Option<OpenTool>,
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
    /// The Sort button's menu, flat: its columns are the active list's.
    Sort,
    Menu(Menu),
}

/// What the command bar shows of other parts: the filter with its chips (`None` while its group is hidden) and the
/// shelf's button.
pub(super) struct CommandBarInputs {
    pub(super) filter: Option<AnyElement>,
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
        let layout = SettingsStore::read(cx).layout.toolbar.clone();
        let CommandBarInputs { mut filter, shelf } = inputs;
        let mut shelf = Some(shelf);
        let look = ButtonLook { compact, list: ListLook::of(states.read(), cx) };
        // The groups before the filter give way to the open filter in narrow windows.
        let mut left = div().flex().min_w_0().overflow_hidden().items_center().gap(px(2.0));
        let mut right = div().flex().flex_none().items_center().gap(px(2.0));
        // The filter or, while it is hidden, its gap, once the row has reached the filter's place: the groups after
        // it go to the right edge.
        let mut middle: Option<AnyElement> = None;
        // Whether the row has something a group's divider would set it apart from; the gap does that by itself.
        let mut started = false;
        for group in ToolbarGroup::ALL {
            let buttons: Vec<AnyElement> = match toolbar_groups::content(group) {
                ToolbarContent::Filter => {
                    let filter = filter.take();
                    started = filter.is_some();
                    middle = Some(filter.unwrap_or_else(|| div().flex_1().into_any_element()));
                    continue;
                }
                _ if layout.visibility(group) == Visibility::Hidden => continue,
                ToolbarContent::CustomCommands => custom_buttons(states, p, window, cx),
                ToolbarContent::Items(items) => {
                    items.iter().filter_map(|&item| self.item_button(item, &mut shelf, look, states, p, cx)).collect()
                }
            };
            if buttons.is_empty() {
                continue;
            }
            let side = if middle.is_some() { &mut right } else { &mut left };
            let mut placed = std::mem::replace(side, div());
            if started {
                placed = placed.child(toolbar::divider(p));
            }
            *side = placed.children(buttons);
            started = true;
        }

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
            .children(middle)
            .child(right)
    }

    /// The button of `item`; the shelf's button is `shelf`, there once.
    fn item_button(
        &self,
        item: ToolbarItem,
        shelf: &mut Option<AnyElement>,
        look: ButtonLook,
        states: &CommandStates<'_>,
        p: &Palette,
        cx: &mut Context<Root>,
    ) -> Option<AnyElement> {
        Some(match item {
            ToolbarItem::Run(button) => run_button(command_item(button, states, cx), button.cmd, p, cx),
            ToolbarItem::Menu(button) => {
                let el = self.drop_down(button, button.item(look), p, cx);
                el.when_some(button.min_width(), |el, width| el.min_w(px(width))).into_any_element()
            }
            ToolbarItem::ZoomReset => zoom_reset_button(states, p, cx),
            ToolbarItem::FolderView => folder_view_button(states.read(), p, cx),
            ToolbarItem::Shell => {
                let tip = Some(tr_mark!("toolbar.show_hide_shell"));
                let item = command_item(ToolbarCommand { id: "shell", cmd: Cmd::ToggleShell, tip }, states, cx);
                // The click took the keyboard from the shell, so Ctrl+`'s "hide when focused" does not apply here.
                toolbar::button(item, p)
                    .on_click(cx.listener(|root, _, window, cx| {
                        root.with_part(workspace::at, window, cx, |w, wcx| w.shells().shell_button(wcx));
                    }))
                    .into_any_element()
            }
            ToolbarItem::Shelf => return shelf.take(),
        })
    }

    /// `button` with its drop-down menu shown right under it; where the button steps through its choices, the mouse
    /// wheel and Ctrl+click do that instead.
    fn drop_down(
        &self,
        button: ToolButton,
        item: Item,
        p: &Palette,
        cx: &mut Context<Root>,
    ) -> gpui::Stateful<gpui::Div> {
        let open = self.tools().open.as_ref().filter(|open| open.button == button).map(|open| open.popup.clone());
        toolbar::button(item, p)
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    let modifiers = e.modifiers;
                    root.with_part(menus::at, window, cx, |m, wcx| m.tool_pressed(button, modifiers, wcx));
                }),
            )
            .when_some(button.cycle(), |d, what| {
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

    /// A press on `button`: with Ctrl a step through its choices where it has some (Shift: back), else its
    /// drop-down opens or closes.
    fn tool_pressed(&mut self, button: ToolButton, modifiers: Modifiers, wcx: &mut WinCx<'_, '_>) {
        wcx.cx.stop_propagation();
        if let Some(what) = button.cycle().filter(|_| modifiers.control) {
            self.tools_mut().close();
            wcx.request(WindowRequest::Cycle(what, if modifiers.shift { Step::Previous } else { Step::Next }));
        } else if self.tools().open.as_ref().is_some_and(|open| open.button == button) {
            self.tools_mut().close();
        } else {
            wcx.request(WindowRequest::Menu(MenuRequest::Tool(button)));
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

    /// The mouse wheel over the zoom level: one zoom step per notch, up larger, down smaller (touchpads: per row
    /// height scrolled).
    fn zoom_wheel(&mut self, delta: ScrollDelta, wcx: &mut WinCx<'_, '_>) {
        wcx.cx.stop_propagation();
        let steps = self.tools_mut().wheel_steps(delta);
        let step = if steps > 0 { ZoomStep::Out } else { ZoomStep::In };
        for _ in 0..steps.unsigned_abs() {
            wcx.request(WindowRequest::Run(Cmd::Zoom(ZoomChange::Step(step))));
        }
    }

    /// Opens `button`'s drop-down with `entries` (the window built them, [`drop_down_entries`]).
    pub(super) fn open_tool(&mut self, button: ToolButton, entries: Vec<MenuEntry>, wcx: &mut WinCx<'_, '_>) {
        let popup = PopupMenu::open(entries, wcx.window, wcx.cx);
        let closed = wcx.cx.subscribe_in(&popup, wcx.window, |root, _, _: &MenuEvent, window, cx| {
            root.with_part(menus::at, window, cx, Menus::tool_closed);
        });
        self.tools_mut().open = Some(OpenTool { button, popup, _closed: closed });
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

/// The button between the two zoom steps: it takes the zoom back to the size the view starts with and shows the
/// view's zoom level in percent; in a view without a level (it zooms smoothly, moves a camera or does not zoom) and
/// without a list it shows the command's icon. The mouse wheel over it zooms like the two steps beside it.
fn zoom_reset_button(states: &CommandStates<'_>, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
    let wheel = cx.listener(|root, e: &ScrollWheelEvent, window, cx| {
        let delta = e.delta;
        root.with_part(menus::at, window, cx, |m, wcx| m.zoom_wheel(delta, wcx));
    });
    div().flex_none().on_scroll_wheel(wheel).child(zoom_reset_face(states, p, cx)).into_any_element()
}

/// The zoom button itself: the level in percent or the command's icon.
fn zoom_reset_face(states: &CommandStates<'_>, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
    let cmd = Cmd::Zoom(ZoomChange::Reset);
    let item = command_item(ToolbarCommand { id: "zoom_reset", cmd, tip: None }, states, cx);
    let level = states.read().active_pane().and_then(|pane| pane.read(cx).shown(cx).zoom_level(cx));
    match level {
        Some(level) => {
            let mut shown = item;
            shown.icon = None;
            let shown = shown.named(tf!("format.percent", level.percent()));
            let enabled = shown.enabled;
            // As wide as its longest text, so the buttons after it stay where they are from step to step.
            toolbar::button(shown, p)
                .min_w(px(m::TOOL_ZOOM_LEVEL))
                .on_click(cx.listener(move |root, _, window, cx| {
                    if enabled {
                        root.run_command(cmd, window, cx);
                    }
                }))
                .into_any_element()
        }
        None => run_button(item, cmd, p, cx),
    }
}

/// The buttons of the custom commands marked "Show as a button": the program's icon, its name when there is none.
fn custom_buttons(states: &CommandStates<'_>, p: &Palette, window: &Window, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let commands = &SettingsStore::read(cx).tools.custom_commands;
    let shown: Vec<CustomButton> = filemar_core::custom_commands::ready(commands)
        .filter(|c| c.on_toolbar)
        .filter_map(|c| {
            let program = c.call.program.as_ref()?.to_string();
            let applies = super::item_actions::custom_applies(states.read(), c, cx);
            Some(CustomButton { id: c.id, name: c.name.clone(), program, applies })
        })
        .collect();
    let mut buttons = Vec::with_capacity(shown.len());
    for CustomButton { id, name, program, applies } in shown {
        let item = Item::plain(("custom", id.get())).tooltip(name.clone()).enabled(applies);
        let item = match custom_icon(&program, window, cx) {
            Some(icon) => {
                let opacity = if applies { 1.0 } else { 0.45 };
                item.image(gpui::img(icon.image).size(px(m::ICON_SMALL)).opacity(opacity).into_any_element())
            }
            None => item.named(name),
        };
        let button = toolbar::button(item, p).on_click(cx.listener(move |root, _, window, cx| {
            if applies {
                root.with_part(item_actions::at, window, cx, |_, wcx| item_actions::run_custom_command(id, wcx));
            }
        }));
        buttons.push(button.into_any_element());
    }
    buttons
}

/// What `button` shows: its command's icon (the label when it has none), whether it can run and is on, and the
/// tooltip with the shortcut.
fn command_item(button: ToolbarCommand, states: &CommandStates<'_>, cx: &mut Context<Root>) -> Item {
    let command = Command::get(button.cmd);
    let item = match command.glyph {
        Some(glyph) => Item::icon(button.id, glyph),
        None => Item::plain(button.id).named(command.text()),
    };
    let tooltip = match button.tip {
        Some(tip) => command.tooltip_as(t(tip), cx),
        None => command.tooltip(cx),
    };
    item.checked(states.checked(button.cmd, cx) == Some(true)).enabled(states.enabled(button.cmd, cx)).tooltip(tooltip)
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
    let sort_slots;
    let cmds: &[MenuSlot<Cmd>] = match menu {
        DropDown::Menu(menu) => return super::menu_bar::menu_entries(menu, states, cx),
        DropDown::Commands(cmds) | DropDown::Flat(cmds) => cmds,
        DropDown::Sort => {
            sort_slots = super::sort_menu::button_slots(&super::sort_menu::columns(states.read(), cx));
            &sort_slots
        }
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
