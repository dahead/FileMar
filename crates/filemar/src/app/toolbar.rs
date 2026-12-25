//! The command bar below the address row: a row of groups ([`ToolbarGroup`]) with a divider between two of them;
//! the user shows and hides each group.
//! The groups before the filter stand at the left edge (New ▾, cut to delete, Sort ▾ / Group by ▾ / View ▾, the zoom
//! buttons, the custom commands marked "Show as a button"), the filter opens in place into a field with the quick
//! filter chips and takes the free width, and the groups after it stand at the right edge (the folder's view,
//! favorite and hidden items; the panes' toggles; the shell button with its menu; shelf and settings). Every button
//! runs a registry command, so enabled and checked states are the same as in the menus. A hidden filter leaves its
//! gap: the groups after its place stay at the right edge. A group of more than one button collapses into one button
//! whose menu holds its buttons: by the user with the grip at its divider, or by itself while the bar's width is too
//! small (`toolbar_fit`). While the bar has the keyboard (Tab or F6), a ring marks the button the keys act on
//! (`toolbar_keys`).

use super::Root;
use super::command_state::CommandStates;
use super::item_actions;
use super::menu_request::OpenedBy;
use super::menus;
use super::menus::Menus;
use super::part::{MenuRequest, WinCx, WinRead, WindowRequest};
use super::toolbar_fit::{BarFit, Measure};
use super::toolbar_groups::{self, BarSlot, FoldCause, GroupForm, ToolStop, ToolbarCommand, ToolbarItem};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::command_menu::MenuSlot::{self, Command as Run, Separator};
use crate::commands::{Cmd, Command, Menu};
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::dropdown::below;
use filemar_core::custom_commands::CustomCommandId;
use filemar_core::step::Step;
use filemar_core::toolbar::{GroupFold, ToolbarGroup};
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_fs::compare::CompareMode;
use filemar_fs::listing::GroupBy;
use filemar_i18n::tr_mark;
use filemar_i18n::{t, tf};
use filemar_ui_base::theme::look::{Dress as _, Part, Seat, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use filemar_view::registry::ModeIcon;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, ScrollDelta, ScrollEvent, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_popup::Layer;
use gpui_popup_menu::{MenuEntry, MenuEvent, MenuItem, PopupMenu, Submenu};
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
    /// A collapsed group: its menu holds the group's buttons.
    Collapsed(ToolbarGroup),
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
            ToolButton::Collapsed(group) => match group {
                ToolbarGroup::New => "collapsed_new",
                ToolbarGroup::Edit => "collapsed_edit",
                ToolbarGroup::Arrange => "collapsed_arrange",
                ToolbarGroup::Zoom => "collapsed_zoom",
                ToolbarGroup::CustomCommands => "collapsed_custom_commands",
                ToolbarGroup::Filter => "collapsed_filter",
                ToolbarGroup::Folder => "collapsed_folder",
                ToolbarGroup::Panes => "collapsed_panes",
                ToolbarGroup::Shell => "collapsed_shell",
                ToolbarGroup::Program => "collapsed_program",
            },
        }
    }

    /// The button's label (message id) where it has one; a collapsed group's menu names its submenu with it.
    fn label(self) -> Option<&'static str> {
        match self {
            ToolButton::New => Some(tr_mark!("common.new")),
            ToolButton::Sort => Some(tr_mark!("toolbar.sort")),
            ToolButton::Group => Some(tr_mark!("common.group_by")),
            ToolButton::View => Some(tr_mark!("common.view")),
            ToolButton::ShellMenu | ToolButton::Collapsed(_) => None,
        }
    }

    /// What the button shows: icon, label (not in a compact bar), drop-down arrow and tooltip; Sort and Group by
    /// (and the collapsed Arrange group) stand out while their choice is in effect and View shows the icon of the
    /// list's mode.
    fn item(self, look: ButtonLook) -> Item {
        let keyboard = filemar_ui_base::keys::keyboard();
        let command = keyboard.command().label(keyboard);
        let (glyph, tip) = match self {
            ToolButton::New => (Some(Glyph::New), t("toolbar.new_folder_text_document").to_owned()),
            ToolButton::Sort => (Some(Glyph::Sort), tf!("toolbar.sort_wheel_next", command)),
            ToolButton::Group => (Some(Glyph::Group), tf!("toolbar.group_wheel_next", command)),
            ToolButton::View => (Some(Glyph::View), tf!("toolbar.view_wheel_next", command, command)),
            ToolButton::ShellMenu => (None, t("toolbar.shell_menu_new_shell").to_owned()),
            ToolButton::Collapsed(group) => (Some(collapsed_glyph(group)), t(group.title()).to_owned()),
        };
        let label = self.label();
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
            ToolButton::Collapsed(ToolbarGroup::Arrange) => item.active(look.list.sorted || look.list.grouped),
            ToolButton::New | ToolButton::ShellMenu | ToolButton::Collapsed(_) => item,
        };
        item.dropdown().seat(look.seat).label(label.filter(|_| !look.compact).map(t)).tooltip(tip)
    }

    /// The least width of a button that is its drop-down arrow alone.
    fn min_width(self) -> Option<f32> {
        match self {
            ToolButton::ShellMenu => Some(m::TOOL_CHEVRON + 8.0),
            ToolButton::New | ToolButton::Sort | ToolButton::Group | ToolButton::View | ToolButton::Collapsed(_) => {
                None
            }
        }
    }

    /// The drop-down the button opens.
    pub(super) fn menu(self) -> DropDown {
        match self {
            ToolButton::New => DropDown::Flat(NEW_MENU),
            ToolButton::Sort => DropDown::Sort,
            ToolButton::Group => DropDown::Flat(GROUP_MENU),
            ToolButton::View => DropDown::Commands(&VIEW_MENU),
            ToolButton::ShellMenu => DropDown::Menu(Menu::Shell),
            ToolButton::Collapsed(group) => DropDown::Collapsed(group),
        }
    }

    /// What the mouse wheel and Ctrl+click over the button step through.
    fn cycle(self) -> Option<Cycle> {
        match self {
            ToolButton::Sort => Some(Cycle::Sort),
            ToolButton::Group => Some(Cycle::Group),
            ToolButton::View => Some(Cycle::View),
            ToolButton::New | ToolButton::ShellMenu | ToolButton::Collapsed(_) => None,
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
    /// Where the button sits in its group.
    seat: Seat,
    /// A narrow window: the buttons show no labels.
    compact: bool,
    list: ListLook,
}

/// The drop-down open under a command bar button.
struct OpenTool {
    button: ToolButton,
    popup: Entity<PopupMenu>,
    /// Opened by the keyboard: closing it gives the keyboard back to the bar, not to the list.
    by: OpenedBy,
    _closed: Subscription,
}

/// The command bar's drop-down menus (the one open under a button and the wheel stepping through a button's
/// choices) and its keyboard: the bar's focus and the button the keys act on.
pub(super) struct ToolMenu {
    open: Option<OpenTool>,
    /// Wheel movement over the Sort / View button not yet turned into a step (touchpads scroll in pixels).
    wheel: f32,
    /// The bar's keyboard focus (given by the window's focus cycle).
    focus: FocusHandle,
    /// The button the keys act on; `None` or a button no longer shown: the first one that can be pressed.
    cursor: Option<ToolStop>,
    /// The bar's fit to the window's width: the groups collapsed because it is too small.
    fit: BarFit,
}

impl ToolMenu {
    pub(super) fn new(cx: &mut App) -> Self {
        ToolMenu { open: None, wheel: 0.0, focus: cx.focus_handle(), cursor: None, fit: BarFit::default() }
    }

    /// The bar's fit to the window's width.
    pub(super) fn fit(&self) -> &BarFit {
        &self.fit
    }

    /// Whether a button's drop-down is open.
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Closes the open drop-down.
    pub(super) fn close(&mut self) {
        self.open = None;
    }

    /// The bar's keyboard focus.
    pub(super) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Gives the bar the keyboard, starting at its first button that can be pressed.
    pub(super) fn enter(&mut self, window: &mut Window, cx: &mut App) {
        self.cursor = None;
        window.focus(&self.focus, cx);
    }

    /// The keys act on `stop` from now on.
    pub(super) fn set_cursor(&mut self, stop: ToolStop) {
        self.cursor = Some(stop);
    }

    /// Where in `stops` the keys act: the cursor's button, else the first one `usable`, else none.
    pub(super) fn cursor_in(&self, stops: &[ToolStop], usable: impl Fn(usize) -> bool) -> Option<usize> {
        self.cursor
            .and_then(|cursor| stops.iter().position(|&s| s == cursor))
            .or_else(|| (0..stops.len()).find(|&i| usable(i)))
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
    /// A collapsed group's buttons, a menu button's menu as a submenu.
    Collapsed(ToolbarGroup),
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
        let CommandBarInputs { mut filter, shelf } = inputs;
        let mut shelf = Some(shelf);
        let list = ListLook::of(states.read(), cx);
        // Without the filter its gap needs no width; groups give way to the filter's width, or to the window's.
        let fit = self.tools().fit.clone();
        if filter.is_none() {
            fit.set_needed(0.0);
        }
        let expanded: Vec<ToolbarGroup> = toolbar_groups::bar_slots(&[], cx)
            .into_iter()
            .filter_map(|slot| match slot {
                BarSlot::Group(shown) if shown.form == GroupForm::Expanded => Some(shown.group),
                BarSlot::Group(_) | BarSlot::Filter => None,
            })
            .collect();
        fit.settle(|group| expanded.contains(&group), window);
        let room = fit.collapsed();
        // The button the keys act on, while the bar has the keyboard.
        let ring = self.tools().focus.is_focused(window).then(|| {
            let stops = toolbar_groups::stops(&room, cx);
            let usable = |i: usize| super::toolbar_keys::press(stops[i], states, cx).is_some();
            self.tools().cursor_in(&stops, usable).map(|i| stops[i])
        });
        let ring = ring.flatten();
        // The groups before the filter give way to the open filter in narrow windows (cut off once all that can
        // have collapsed).
        let mut left = Vec::new();
        let mut right = Vec::new();
        // The filter or, while it is hidden, its gap, once the row has reached the filter's place: the groups after
        // it go to the right edge.
        let mut middle: Option<AnyElement> = None;
        // Whether the row has something a group's divider would set it apart from; the gap does that by itself.
        let mut started = false;
        for slot in toolbar_groups::bar_slots(&room, cx) {
            let shown = match slot {
                BarSlot::Filter => {
                    let filter = filter.take();
                    started = filter.is_some();
                    let gap = || div().flex_1().relative().child(fit.measure(Measure::Room)).into_any_element();
                    middle = Some(filter.unwrap_or_else(gap));
                    continue;
                }
                BarSlot::Group(shown) => shown,
            };
            let buttons: Vec<AnyElement> = shown
                .stops
                .iter()
                .enumerate()
                .filter_map(|(i, &stop)| {
                    let seat = Seat::of(i, shown.stops.len());
                    let look = ButtonLook { seat, compact, list };
                    let button = match stop {
                        ToolStop::Item(item) => self.item_button(item, &mut shelf, look, states, p, cx),
                        ToolStop::Custom(id) => custom_button(id, seat, states, p, window, cx),
                    }?;
                    Some(if ring == Some(stop) { focus_ring(button, p) } else { button })
                })
                .collect();
            if buttons.is_empty() {
                continue;
            }
            let group = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(2.0))
                .relative()
                .children(group_edge(shown.group, shown.form, started, p, cx))
                .child(toolbar::row(p, buttons))
                .child(fit.measure(Measure::Group(shown.group)));
            let side = if middle.is_some() { &mut right } else { &mut left };
            side.push(group);
            started = true;
        }
        let left_needed = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .relative()
            .children(left)
            .child(fit.measure(Measure::LeftNeeded));
        let left = div()
            .flex()
            .min_w_0()
            .overflow_hidden()
            .items_center()
            .relative()
            .child(left_needed)
            .child(fit.measure(Measure::LeftShown));
        let right = div().flex().flex_none().items_center().gap(px(2.0)).children(right);

        div()
            .track_focus(&self.tools().focus)
            .on_key_down(cx.listener(|root, e: &KeyDownEvent, window, cx| root.command_bar_key(e, window, cx)))
            .flex()
            .flex_none()
            // Across the window: as a cached part the bar is laid out as a root and took only its content's width,
            // so the right group followed the left one instead of the window's right edge.
            .w_full()
            .items_center()
            .h(px(m::COMMAND_BAR_HEIGHT))
            .line_height(px(m::LINE_LABEL))
            .px(px(8.0))
            .gap(px(8.0))
            .dress(&p.surface(Part::Bar, State::Rest))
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
        let seat = look.seat;
        Some(match item {
            ToolbarItem::Run(button) => run_button(command_item(button, states, cx).seat(seat), button.cmd, p, cx),
            ToolbarItem::Menu(button) => {
                let el = self.drop_down(button, button.item(look), p, cx);
                el.when_some(button.min_width(), |el, width| el.min_w(px(width))).into_any_element()
            }
            ToolbarItem::ZoomReset => zoom_reset_button(seat, states, p, cx),
            ToolbarItem::FolderView => folder_view_button(seat, states.read(), p, cx),
            ToolbarItem::Shell => {
                let tip = Some(tr_mark!("toolbar.show_hide_shell"));
                let item =
                    command_item(ToolbarCommand { id: "shell", cmd: Cmd::ToggleShell, tip }, states, cx).seat(seat);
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
                d.on_scroll(cx.listener(move |root, e: &ScrollEvent, window, cx| {
                    let delta = e.delta;
                    root.with_part(menus::at, window, cx, |m, wcx| m.tool_wheel(what, delta, wcx));
                }))
            })
            .children(open.map(|entity| PopupMenu::placed(&entity, below(Pixels::ZERO), cx)))
    }

    /// A press on `button`: with Ctrl a step through its choices where it has some (Shift: back), else its
    /// drop-down opens or closes.
    fn tool_pressed(&mut self, button: ToolButton, modifiers: Modifiers, wcx: &mut WinCx<'_, '_>) {
        wcx.cx.stop_propagation();
        if let Some(what) = button.cycle().filter(|_| modifiers.secondary(wcx.cx)) {
            self.tools_mut().close();
            wcx.request(WindowRequest::Cycle(what, if modifiers.shift { Step::Previous } else { Step::Next }));
        } else if self.tools().open.as_ref().is_some_and(|open| open.button == button) {
            self.tools_mut().close();
        } else {
            wcx.request(WindowRequest::Menu(MenuRequest::Tool(button, OpenedBy::Pointer)));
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

    /// Opens `button`'s drop-down with `entries` (the window built them, [`drop_down_entries`]); opened by the
    /// keyboard, with its first entry highlighted.
    pub(super) fn open_tool(
        &mut self,
        button: ToolButton,
        entries: Vec<MenuEntry>,
        by: OpenedBy,
        wcx: &mut WinCx<'_, '_>,
    ) {
        let popup = PopupMenu::open(entries, Layer::WINDOW, wcx.window, wcx.cx);
        if by == OpenedBy::Keyboard {
            popup.update(wcx.cx, |popup, cx| popup.highlight_first(cx));
        }
        let closed = wcx.cx.subscribe_in(&popup, wcx.window, |root, popup, _: &MenuEvent, window, cx| {
            // The chosen entry may have given the keyboard elsewhere (a rename, a dialog): it keeps it.
            let popup_focus = gpui::Focusable::focus_handle(popup.read(cx), cx);
            let refocus = popup_focus.contains_focused(window, cx) || window.focused(cx).is_none();
            root.with_part(menus::at, window, cx, |m, wcx| m.tool_closed(refocus, wcx));
        });
        self.tools_mut().open = Some(OpenTool { button, popup, by, _closed: closed });
    }

    /// The drop-down closed: the list takes the keyboard back; one opened by the keyboard gives it back to the bar
    /// while it still had it (`refocus`).
    fn tool_closed(&mut self, refocus: bool, wcx: &mut WinCx<'_, '_>) {
        let by = self.tools_mut().open.take().map(|open| open.by);
        if by == Some(OpenedBy::Keyboard) {
            if refocus {
                let focus = self.tools().focus.clone();
                wcx.window.focus(&focus, wcx.cx);
            }
        } else {
            wcx.request(WindowRequest::FocusList);
        }
        wcx.request(WindowRequest::Notify);
    }
}

/// The save button left of the favorite star: saves the list's look for the shown folder, which then opens with it
/// (filled: saved and shown; with a dot: saved, but the list shows another look now); a click on a saved view that is
/// shown forgets it.
fn folder_view_button(seat: Seat, read: WinRead<'_>, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
    use crate::list::FolderViewState as State;
    let state = folder_view_state(read, cx);
    let (glyph, cmd, tip) = folder_view_face(state);
    let item = Item::icon("folder_view", glyph)
        .checked(state == State::Saved)
        .enabled(state != State::Unavailable)
        .tooltip(Command::get(cmd).tooltip_as(t(tip), cx))
        .seat(seat);
    run_button(item, cmd, p, cx)
}

/// Whether the shown folder's view is saved, changed since, or can be saved at all.
pub(super) fn folder_view_state(read: WinRead<'_>, cx: &App) -> crate::list::FolderViewState {
    use crate::list::FolderViewState as State;
    read.active_list().map_or(State::Unavailable, |l| l.read(cx).folder_view_state())
}

/// The save button's icon, the command a click runs and its tooltip (a message id) in `state`.
pub(super) fn folder_view_face(state: crate::list::FolderViewState) -> (Glyph, Cmd, &'static str) {
    use crate::list::FolderViewState as State;
    match state {
        State::Saved => (Glyph::Save, Cmd::ForgetFolderView, tr_mark!("toolbar.forget_folder_view")),
        State::Changed => (Glyph::SaveChanged, Cmd::SaveFolderView, tr_mark!("toolbar.save_folder_view_changes")),
        State::Unsaved | State::Unavailable => (Glyph::Save, Cmd::SaveFolderView, tr_mark!("cmd.save_folder_view")),
    }
}

/// The button between the two zoom steps: it takes the zoom back to the size the view starts with and shows the
/// view's zoom level in percent; in a view without a level (it zooms smoothly, moves a camera or does not zoom) and
/// without a list it shows the command's icon. The mouse wheel over it zooms like the two steps beside it.
fn zoom_reset_button(seat: Seat, states: &CommandStates<'_>, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
    let wheel = cx.listener(|root, e: &ScrollEvent, window, cx| {
        let delta = e.delta;
        root.with_part(menus::at, window, cx, |m, wcx| m.zoom_wheel(delta, wcx));
    });
    div().flex_none().on_scroll(wheel).child(zoom_reset_face(seat, states, p, cx)).into_any_element()
}

/// The zoom button itself: the level in percent or the command's icon.
fn zoom_reset_face(seat: Seat, states: &CommandStates<'_>, p: &Palette, cx: &mut Context<Root>) -> AnyElement {
    let cmd = Cmd::Zoom(ZoomChange::Reset);
    let item = command_item(ToolbarCommand { id: "zoom_reset", cmd, tip: None }, states, cx).seat(seat);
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
                // It tells the level even while there is nothing to reset.
                .text_color(p.text)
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

/// The button of custom command `id` (one marked "Show as a button"): the program's icon, its name when there is
/// none; `None` once the command is gone.
fn custom_button(
    id: CustomCommandId,
    seat: Seat,
    states: &CommandStates<'_>,
    p: &Palette,
    window: &Window,
    cx: &mut Context<Root>,
) -> Option<AnyElement> {
    let commands = &SettingsStore::read(cx).tools.custom_commands;
    let command = filemar_core::custom_commands::ready(commands).find(|c| c.id == id)?;
    let (name, program) = (command.name.clone(), command.call.program.as_ref()?.to_string());
    // Whether the command applies to the selection.
    let applies = super::item_actions::custom_applies(states.read(), command, cx);
    let item = Item::plain(("custom", id.get())).tooltip(name.clone()).enabled(applies).seat(seat);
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
    Some(button.into_any_element())
}

/// `button` with the ring that marks the command bar's button the keys act on.
fn focus_ring(button: AnyElement, p: &Palette) -> AnyElement {
    let ring =
        div().absolute().inset_0().rounded(px(m::RADIUS_CONTROL as f32)).border_2().border_color(p.look.focus_line(p));
    div().relative().flex_none().child(button).child(ring).into_any_element()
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
        DropDown::Collapsed(group) => return collapsed_entries(group, states, cx),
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

/// The menu of collapsed `group`: its buttons as entries, a menu button's menu as a submenu named like the button
/// (the shell's arrow after a separator, as entries); collapsed by the user, "Expand" at the end.
fn collapsed_entries(group: ToolbarGroup, states: &CommandStates<'_>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for stop in toolbar_groups::group_stops(group, cx) {
        let cmd = match stop {
            ToolStop::Item(ToolbarItem::Run(button)) => button.cmd,
            ToolStop::Item(ToolbarItem::Menu(button)) => {
                let menu = drop_down_entries(button.menu(), states, cx);
                match button.label() {
                    Some(label) => entries.push(Submenu::new(t(label), menu).into()),
                    None => {
                        entries.push(MenuEntry::Separator);
                        entries.extend(menu);
                    }
                }
                continue;
            }
            ToolStop::Item(ToolbarItem::ZoomReset) => Cmd::Zoom(ZoomChange::Reset),
            ToolStop::Item(ToolbarItem::FolderView) => folder_view_face(folder_view_state(states.read(), cx)).1,
            ToolStop::Item(ToolbarItem::Shell) => Cmd::ToggleShell,
            ToolStop::Item(ToolbarItem::Shelf) => Cmd::ShowShelf,
            ToolStop::Custom(id) => {
                let commands = &SettingsStore::read(cx).tools.custom_commands;
                if let Some(command) = filemar_core::custom_commands::ready(commands).find(|c| c.id == id) {
                    entries.push(super::menu_extras::custom_entry(command, states, cx));
                }
                continue;
            }
        };
        entries.push(states.entry(cmd, cx));
    }
    if SettingsStore::read(cx).layout.toolbar.fold(group) == GroupFold::Collapsed {
        entries.push(MenuEntry::Separator);
        entries.push(
            MenuItem::new(tf!("toolbar.expand_group", t(group.title())), move |_, cx| {
                SettingsStore::change(cx, |s| s.layout.toolbar.set_fold(group, GroupFold::Expanded));
            })
            .into(),
        );
    }
    entries
}

/// The icon of collapsed `group`'s button.
fn collapsed_glyph(group: ToolbarGroup) -> Glyph {
    match group {
        ToolbarGroup::New => Glyph::New,
        ToolbarGroup::Edit => Glyph::Cut,
        ToolbarGroup::Arrange => Glyph::Sort,
        ToolbarGroup::Zoom => Glyph::Zoom,
        ToolbarGroup::CustomCommands => Glyph::Terminal,
        ToolbarGroup::Filter => Glyph::Filter,
        ToolbarGroup::Folder => Glyph::Star,
        ToolbarGroup::Panes => Glyph::NavPane,
        ToolbarGroup::Shell => Glyph::Terminal,
        ToolbarGroup::Program => Glyph::Gear,
    }
}

/// What stands before a group's buttons: the divider (`line`: something stands before it in the row) and, where the
/// user can collapse or expand the group, the grip that does so: over it the pointer sees an arrow instead of the
/// line. A group the bar collapsed for its width, or with one button, has the divider alone.
fn group_edge(
    group: ToolbarGroup,
    form: GroupForm,
    line: bool,
    p: &Palette,
    cx: &mut Context<Root>,
) -> Option<AnyElement> {
    let fold = match form {
        GroupForm::Expanded => GroupFold::Collapsed,
        GroupForm::Collapsed(FoldCause::User) => GroupFold::Expanded,
        GroupForm::Single | GroupForm::Collapsed(FoldCause::Room) => {
            return line.then(|| toolbar::divider(p).into_any_element());
        }
    };
    let tip = match fold {
        GroupFold::Collapsed => tf!("toolbar.collapse_group", t(group.title())),
        GroupFold::Expanded => tf!("toolbar.expand_group", t(group.title())),
    };
    const GRIP: &str = "toolbar_grip";
    let arrow = toolbar::fold_arrow(fold, p.text_secondary);
    let grip = div()
        .id(("toolbar_grip", group as usize))
        .group(GRIP)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(13.0))
        .h(px(m::TOOL_BUTTON))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .hover(|s| s.bg(filemar_ui_base::theme::mix(p.layer, p.text, 0.09)))
        .tooltip(crate::widgets::Tooltip::text(tip))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |_, _, _, cx| {
            SettingsStore::change(cx, |s| s.layout.toolbar.set_fold(group, fold));
        }))
        .when(line, |d| {
            d.child(
                div()
                    .w(px(1.0))
                    .h(px(20.0))
                    .dress(&p.surface(Part::ToolDivider, State::Rest))
                    .group_hover(GRIP, |s| s.invisible()),
            )
        })
        .child(div().absolute().invisible().group_hover(GRIP, |s| s.visible()).child(arrow));
    Some(grip.into_any_element())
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
