//! The system's menu bar at the top of the screen (macOS): the rows of the window's menu bar as the system's own menu
//! items, with the menus a Mac program has besides them: the program's own (About, Settings, Hide, Quit) and Window.
//!
//! The bar is built again only when its rows change (another view or its columns, a new tag, the UI language, a shortcut):
//! [`follow`] compares them with every frame of the active window. Whether an item can be chosen and its mark are
//! asked for when its menu opens ([`state`]). A shortcut reaches the window first; the system looks it up in the menu
//! bar only when the window did nothing with it, so an item must not do what the window just refused: [`Reach`].

use super::Root;
use super::found::{ChoiceState, Mark};
use super::keyboard::{field_key, typing};
use super::menu_row::{MenuChoice, MenuRow};
use super::part::WinRead;
use super::terminal_actions::Shells;
use crate::commands::{Cmd, Command, Menu, keymap};
use filemar_core::APP_NAME;
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_i18n::t;
use filemar_platform::MenuBarPlace;
use filemar_ui_base::keys::{AsKeystroke, keyboard};
use gpui::{Action, App, Context, Global, Keystroke, MenuCheck, MenuItemState, SharedString, Window, WindowHandle};

/// What an item of the system's menu bar chooses.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = filemar, no_json)]
enum SystemChoice {
    /// What the window's menu bar has as well.
    Shared(MenuChoice),
    /// What only a Mac program's menus have.
    Mac(MacChoice),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MacChoice {
    HideApp,
    HideOthers,
    ShowAll,
    Minimize,
    Zoom,
}

/// A menu of the bar.
#[derive(PartialEq)]
struct SystemMenu {
    name: SharedString,
    rows: Vec<MenuRow<SystemChoice>>,
}

/// The menus the system shows.
#[derive(Default)]
struct SystemMenuBar(Vec<SystemMenu>);

impl Global for SystemMenuBar {}

/// Commands that stand in the program's own menu instead of the one the table names.
const APP_MENU: [Cmd; 4] = [Cmd::About, Cmd::Settings, Cmd::CheckForUpdates, Cmd::Exit];

/// Answers the system's menu bar, where there is one.
pub(crate) fn install(cx: &mut App) {
    if filemar_platform::current().capabilities().menu_bar != MenuBarPlace::System {
        return;
    }
    cx.set_global(SystemMenuBar::default());
    // The window is lent out while its action is dispatched.
    cx.on_action(|choice: &SystemChoice, cx| {
        let choice = choice.clone();
        cx.defer(move |cx| choice.choose(cx));
    });
    cx.on_menu_item_state(|action, cx| action.as_any().downcast_ref::<SystemChoice>().map(|choice| choice.state(cx)));
}

/// Shows the menus of the active window `read` reads, when they are not those shown already.
pub(super) fn follow(read: WinRead<'_>, window: &Window, cx: &mut App) {
    let Some(bar) = cx.try_global::<SystemMenuBar>() else { return };
    if !window.is_window_active() && !bar.0.is_empty() {
        return;
    }
    let menus = menus(read, cx);
    if bar.0 == menus {
        return;
    }
    cx.set_menus(menus.iter().map(SystemMenu::native));
    cx.set_global(SystemMenuBar(menus));
}

fn menus(read: WinRead<'_>, cx: &App) -> Vec<SystemMenu> {
    let columns = super::sort_menu::columns(read, cx);
    let registry = super::views::registry();
    let view = read.active_list().map(|list| registry.specs()[registry.shown_index(list.read(cx).mode())].id);
    // The system shows what cannot run now in gray; the commands of views not shown would be most of the View menu.
    let wanted = |cmd: Cmd| {
        !APP_MENU.contains(&cmd) && cmd.view_cmd().is_none_or(|cmd| view.is_some_and(|view| cmd.is_for(view)))
    };
    let shared = |menu: Menu| {
        let rows = super::menu_bar::rows(menu, &columns, wanted, cx);
        let rows = rows.into_iter().map(|row| row.map(&SystemChoice::Shared)).collect();
        SystemMenu { name: menu.label().into(), rows }
    };
    let mut menus = vec![app_menu(cx)];
    for menu in Menu::ALL {
        // As in every Mac program, Window stands before Help.
        if menu == Menu::Help {
            menus.push(window_menu(cx));
        }
        menus.push(shared(menu));
    }
    menus
}

/// The program's own menu.
fn app_menu(cx: &App) -> SystemMenu {
    let command = |cmd: Cmd, name| MenuRow::command(Command::get(cmd), cx).named(name).map(&SystemChoice::Shared);
    let own = |cmd: Cmd| command(cmd, Command::get(cmd).text());
    let rows = vec![
        own(Cmd::About),
        MenuRow::Separator,
        own(Cmd::Settings),
        own(Cmd::CheckForUpdates),
        MenuRow::Separator,
        MacChoice::HideApp.row(cx),
        MacChoice::HideOthers.row(cx),
        MacChoice::ShowAll.row(cx),
        MenuRow::Separator,
        command(Cmd::Exit, t("menu.quit_filemar")),
    ];
    SystemMenu { name: APP_NAME.into(), rows }
}

fn window_menu(cx: &App) -> SystemMenu {
    SystemMenu { name: t("menu.window").into(), rows: vec![MacChoice::Minimize.row(cx), MacChoice::Zoom.row(cx)] }
}

impl SystemMenu {
    fn native(&self) -> gpui::Menu {
        gpui::Menu::new(self.name.clone()).items(self.rows.iter().map(native_item))
    }
}

fn native_item(row: &MenuRow<SystemChoice>) -> gpui::MenuItem {
    match row {
        MenuRow::Separator => gpui::MenuItem::separator(),
        MenuRow::Choice(row) => {
            // A key that types text stays out of the menu bar, which would take it from whatever does not answer it.
            let shortcut = row.shortcut.filter(|s| !keyboard().types_with(s.modifiers) || s.key.is_function_key());
            gpui::MenuItem::action(row.name.clone(), row.choice.clone()).shortcut(shortcut.map(AsKeystroke::keystroke))
        }
        MenuRow::Submenu { name, rows } => {
            gpui::MenuItem::submenu(gpui::Menu::new(name.clone()).items(rows.iter().map(native_item)))
        }
    }
}

/// The window in front.
fn active(cx: &App) -> Option<WindowHandle<Root>> {
    cx.active_window().and_then(crate::windows::root)
}

impl SystemChoice {
    fn choose(&self, cx: &mut App) {
        match self {
            SystemChoice::Shared(choice) => {
                if let Some(window) = active(cx) {
                    let _ = window.update(cx, |root, window, cx| choose_in(root, choice, window, cx));
                }
            }
            SystemChoice::Mac(choice) => choice.choose(cx),
        }
    }

    /// How its item looks now.
    fn state(&self, cx: &mut App) -> MenuItemState {
        let ChoiceState { enabled, mark } = match self {
            SystemChoice::Shared(choice) => active(cx)
                .and_then(|window| window.update(cx, |root, window, cx| state_in(root, choice, window, cx)).ok())
                .unwrap_or(ChoiceState { enabled: false, mark: Mark::None }),
            SystemChoice::Mac(choice) => ChoiceState { enabled: choice.enabled(cx), mark: Mark::None },
        };
        let check = match mark {
            Mark::None => None,
            Mark::Off => Some(MenuCheck::Off),
            Mark::On => Some(MenuCheck::On),
            Mark::Partial => Some(MenuCheck::Mixed),
        };
        MenuItemState { enabled, check }
    }
}

impl MacChoice {
    fn row(self, cx: &App) -> MenuRow<SystemChoice> {
        const CMD_ALT: Modifiers = Modifiers::CMD.plus(Modifiers::ALT);
        let (name, shortcut) = match self {
            MacChoice::HideApp => (t("menu.hide_filemar"), Some(KeyboardShortcut::new(Modifiers::CMD, Key::H))),
            MacChoice::HideOthers => (t("menu.hide_others"), Some(KeyboardShortcut::new(CMD_ALT, Key::H))),
            MacChoice::ShowAll => (t("menu.show_all"), None),
            MacChoice::Minimize => (t("window.minimize"), Some(KeyboardShortcut::new(Modifiers::CMD, Key::M))),
            MacChoice::Zoom => (t("menu.zoom"), None),
        };
        // The user's own shortcuts go first.
        let shortcut = shortcut.filter(|&s| keymap::command_for(s, cx).is_none());
        MenuRow::choice(SystemChoice::Mac(self), name, shortcut)
    }

    fn enabled(self, cx: &App) -> bool {
        match self {
            MacChoice::HideApp | MacChoice::HideOthers | MacChoice::ShowAll => true,
            MacChoice::Minimize | MacChoice::Zoom => active(cx).is_some(),
        }
    }

    fn choose(self, cx: &mut App) {
        let in_window = |cx: &mut App, f: fn(&Window)| {
            if let Some(window) = active(cx) {
                let _ = window.update(cx, |_, window, _| f(window));
            }
        };
        match self {
            MacChoice::HideApp => cx.hide(),
            MacChoice::HideOthers => cx.hide_other_apps(),
            MacChoice::ShowAll => cx.unhide_other_apps(),
            MacChoice::Minimize => in_window(cx, Window::minimize_window),
            MacChoice::Zoom => in_window(cx, Window::zoom_window),
        }
    }
}

/// Where a command chosen in the menu bar goes.
enum Reach {
    /// The window runs it.
    Window,
    /// The text field or the shell with the keyboard gets the keys it knows the command by.
    Focused(Keystroke),
    /// Nowhere: the keyboard is in a field, a shell or a dialog that has no use for it.
    Nowhere,
}

impl Reach {
    fn of(cmd: Cmd, root: &Root, window: &Window, cx: &App) -> Reach {
        let command = Command::get(cmd);
        let press = || {
            let keys = command.default_shortcut.map(|s| Reach::Focused(s.keystroke()));
            keys.unwrap_or(Reach::Nowhere)
        };
        if typing(window) {
            if matches!(cmd, Cmd::Undo | Cmd::Redo | Cmd::Cut | Cmd::Copy | Cmd::Paste | Cmd::SelectAll) {
                return press();
            }
            if keymap::applying(cmd, cx).is_some_and(|s| field_key(s, false)) {
                return Reach::Nowhere;
            }
        }
        if root.is_modal() {
            return Reach::Nowhere;
        }
        // The list's selection is out of the user's sight while a shell has the keyboard.
        if Shells::focused_terminal(&root.workspace.tabs, window, cx).is_some() {
            return match cmd {
                Cmd::Copy | Cmd::Paste => press(),
                Cmd::Undo | Cmd::Redo => Reach::Nowhere,
                _ if command.acts_on_items() => Reach::Nowhere,
                _ => Reach::Window,
            };
        }
        Reach::Window
    }
}

/// Does what `choice` says in window `root`.
fn choose_in(root: &mut Root, choice: &MenuChoice, window: &mut Window, cx: &mut Context<Root>) {
    match choice {
        MenuChoice::Command(cmd) => match Reach::of(*cmd, root, window, cx) {
            Reach::Window => root.run_command(*cmd, window, cx),
            // The keys go through the window, which is lent out here.
            Reach::Focused(keys) => window.defer(cx, move |window, cx| {
                window.dispatch_keystroke(keys, cx);
            }),
            Reach::Nowhere => {}
        },
        MenuChoice::Found(found) if !root.is_modal() => found.choose(root, window, cx),
        MenuChoice::Found(_) => {}
    }
}

/// How the item of `choice` looks while window `root` is in front.
fn state_in(root: &Root, choice: &MenuChoice, window: &Window, cx: &App) -> ChoiceState {
    match choice {
        MenuChoice::Command(cmd) => ChoiceState {
            enabled: match Reach::of(*cmd, root, window, cx) {
                Reach::Window => root.command_enabled(*cmd, cx),
                Reach::Focused(_) => true,
                Reach::Nowhere => false,
            },
            mark: root.command_checked(*cmd, window, cx).map_or(Mark::None, Mark::of),
        },
        MenuChoice::Found(found) => {
            let state = found.state(root.win_read(), cx);
            ChoiceState { enabled: state.enabled && !root.is_modal(), ..state }
        }
    }
}
