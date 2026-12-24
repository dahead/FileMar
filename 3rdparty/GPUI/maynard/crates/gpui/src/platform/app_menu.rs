use crate::{Action, App, Keystroke, Platform, SharedString};
use std::rc::Rc;

/// A menu of the application, either a main menu or a submenu
#[derive(Clone)]
pub struct Menu {
    /// The name of the menu
    pub name: SharedString,

    /// The items in the menu
    pub items: Vec<MenuItem>,

    /// Whether this menu is disabled
    pub disabled: bool,
}

impl Menu {
    /// Create a new Menu with the given name
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            items: vec![],
            disabled: false,
        }
    }

    /// Set items to be in this menu
    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// Set whether this menu is disabled
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Returns this menu unchanged.
    #[deprecated(since = "0.4.0", note = "Menu already owns its contents")]
    pub fn owned(self) -> Self {
        self
    }
}

/// OS menus are menus that are recognized by the operating system
/// This allows the operating system to provide specialized items for
/// these menus
#[derive(Clone)]
pub struct OsMenu {
    /// The name of the menu
    pub name: SharedString,

    /// The type of menu
    pub menu_type: SystemMenuType,
}

impl OsMenu {
    /// Returns this menu unchanged.
    #[deprecated(since = "0.4.0", note = "OsMenu already owns its contents")]
    pub fn owned(self) -> Self {
        self
    }
}

/// The type of system menu
#[derive(Copy, Clone, Eq, PartialEq)]
pub enum SystemMenuType {
    /// The 'Services' menu in the Application menu on macOS
    Services,
}

/// The different kinds of items that can be in a menu
pub enum MenuItem {
    /// A separator between items
    Separator,

    /// A submenu
    Submenu(Menu),

    /// A menu, managed by the system (for example, the Services menu on macOS)
    SystemMenu(OsMenu),

    /// An action that can be performed
    Action {
        /// The name of this menu item
        name: SharedString,

        /// The action to perform when this menu item is selected
        action: Box<dyn Action>,

        /// The OS Action that corresponds to this action, if any
        /// See [`OsAction`] for more information
        os_action: Option<OsAction>,

        /// Whether this action is checked
        checked: bool,

        /// Whether this action is disabled
        disabled: bool,

        /// maynard: the keys shown with the item and caught by the menu when no window handles them.
        /// `None` uses the first key binding of the action.
        shortcut: Option<Keystroke>,
    },
}

impl MenuItem {
    /// Creates a new menu item that is a separator
    pub fn separator() -> Self {
        Self::Separator
    }

    /// Creates a new menu item that is a submenu
    pub fn submenu(menu: Menu) -> Self {
        Self::Submenu(menu)
    }

    /// Creates a new submenu that is populated by the OS
    pub fn os_submenu(name: impl Into<SharedString>, menu_type: SystemMenuType) -> Self {
        Self::SystemMenu(OsMenu {
            name: name.into(),
            menu_type,
        })
    }

    /// Creates a new menu item that invokes an action
    pub fn action(name: impl Into<SharedString>, action: impl Action) -> Self {
        Self::Action {
            name: name.into(),
            action: Box::new(action),
            os_action: None,
            checked: false,
            disabled: false,
            shortcut: None,
        }
    }

    /// Creates a new menu item that invokes an action and has an OS action
    pub fn os_action(
        name: impl Into<SharedString>,
        action: impl Action,
        os_action: OsAction,
    ) -> Self {
        Self::Action {
            name: name.into(),
            action: Box::new(action),
            os_action: Some(os_action),
            checked: false,
            disabled: false,
            shortcut: None,
        }
    }

    /// maynard: Set the keys shown with this menu item, for applications that handle their shortcuts
    /// without key bindings
    ///
    /// Only for [`MenuItem::Action`], otherwise, will be ignored
    pub fn shortcut(mut self, keystroke: Option<Keystroke>) -> Self {
        match &mut self {
            MenuItem::Action { shortcut, .. } => {
                *shortcut = keystroke;
            }
            MenuItem::Separator | MenuItem::Submenu(_) | MenuItem::SystemMenu(_) => {}
        }
        self
    }

    /// Returns this item unchanged.
    #[deprecated(since = "0.4.0", note = "MenuItem already owns its contents")]
    pub fn owned(self) -> Self {
        self
    }

    /// Set whether this menu item is checked
    ///
    /// Only for [`MenuItem::Action`], otherwise, will be ignored
    pub fn checked(mut self, checked: bool) -> Self {
        match &mut self {
            MenuItem::Action { checked: old, .. } => {
                *old = checked;
            }
            MenuItem::Separator | MenuItem::Submenu(_) | MenuItem::SystemMenu(_) => {}
        }
        self
    }

    /// Returns whether this menu item is checked
    ///
    /// Only for [`MenuItem::Action`], otherwise, returns false
    #[inline]
    pub fn is_checked(&self) -> bool {
        match self {
            MenuItem::Action { checked, .. } => *checked,
            MenuItem::Separator | MenuItem::Submenu(_) | MenuItem::SystemMenu(_) => false,
        }
    }

    /// Set whether this menu item is disabled
    pub fn disabled(mut self, disabled: bool) -> Self {
        match &mut self {
            MenuItem::Action { disabled: old, .. } => {
                *old = disabled;
            }
            MenuItem::Submenu(submenu) => {
                submenu.disabled = disabled;
            }
            MenuItem::Separator | MenuItem::SystemMenu(_) => {}
        }
        self
    }

    /// Returns whether this menu item is disabled
    ///
    /// Only for [`MenuItem::Action`] and [`MenuItem::Submenu`], otherwise, returns false
    #[inline]
    pub fn is_disabled(&self) -> bool {
        match self {
            MenuItem::Action { disabled, .. } => *disabled,
            MenuItem::Submenu(submenu) => submenu.disabled,
            MenuItem::Separator | MenuItem::SystemMenu(_) => false,
        }
    }
}

/// Compatibility alias for [`Menu`].
#[deprecated(since = "0.4.0", note = "use Menu instead")]
pub type OwnedMenu = Menu;
/// Compatibility alias for [`MenuItem`].
#[deprecated(since = "0.4.0", note = "use MenuItem instead")]
pub type OwnedMenuItem = MenuItem;
/// Compatibility alias for [`OsMenu`].
#[deprecated(since = "0.4.0", note = "use OsMenu instead")]
pub type OwnedOsMenu = OsMenu;

impl Clone for MenuItem {
    fn clone(&self) -> Self {
        match self {
            Self::Separator => Self::Separator,
            Self::Submenu(submenu) => Self::Submenu(submenu.clone()),
            Self::Action {
                name,
                action,
                os_action,
                checked,
                disabled,
                shortcut,
            } => Self::Action {
                name: name.clone(),
                action: action.boxed_clone(),
                os_action: *os_action,
                checked: *checked,
                disabled: *disabled,
                shortcut: shortcut.clone(),
            },
            Self::SystemMenu(os_menu) => Self::SystemMenu(os_menu.clone()),
        }
    }
}

// TODO: As part of the global selections refactor, these should
// be moved to GPUI-provided actions that make this association
// without leaking the platform details to GPUI users

/// OS actions are actions that are recognized by the operating system
/// This allows the operating system to provide specialized behavior for
/// these actions
#[derive(Copy, Clone, Eq, PartialEq)]
pub enum OsAction {
    /// The 'cut' action
    Cut,

    /// The 'copy' action
    Copy,

    /// The 'paste' action
    Paste,

    /// The 'select all' action
    SelectAll,

    /// The 'undo' action
    Undo,

    /// The 'redo' action
    Redo,
}

/// maynard: The mark in front of a menu item.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum MenuCheck {
    /// No mark
    Off,

    /// A check mark
    On,

    /// A dash: true for some of the things the item concerns
    Mixed,
}

/// maynard: How a menu item looks at the moment its menu opens.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct MenuItemState {
    /// Whether the item can be chosen
    pub enabled: bool,

    /// The mark in front of it; `None` keeps the one the item was built with
    pub check: Option<MenuCheck>,
}

pub(crate) type MenuItemStates = Rc<dyn Fn(&dyn Action, &mut App) -> Option<MenuItemState>>;

impl App {
    /// maynard: Asks `states` how the item of an action looks whenever its menu opens or its shortcut
    /// is pressed, so the menu bar needs no rebuilding when only that changes. `None` leaves the
    /// item enabled while its action is available. Only used on macOS.
    pub fn on_menu_item_state(
        &mut self,
        states: impl Fn(&dyn Action, &mut App) -> Option<MenuItemState> + 'static,
    ) {
        self.menu_item_states = Some(Rc::new(states));
    }

    fn menu_item_state(&mut self, action: &dyn Action) -> MenuItemState {
        self.menu_item_states
            .clone()
            .and_then(|states| states(action, self))
            .unwrap_or_else(|| MenuItemState {
                enabled: self.is_action_available(action),
                check: None,
            })
    }
}

pub(crate) fn init_app_menus(platform: &dyn Platform, cx: &App) {
    platform.on_will_open_app_menu(Box::new({
        let cx = cx.to_async();
        move || {
            if let Some(app) = cx.app.upgrade() {
                app.borrow_mut().update(|cx| cx.clear_pending_keystrokes());
            }
        }
    }));

    platform.on_validate_app_menu_command(Box::new({
        let cx = cx.to_async();
        move |action| {
            cx.app
                .upgrade()
                .map(|app| app.borrow_mut().update(|cx| cx.menu_item_state(action)))
                .unwrap_or(MenuItemState {
                    enabled: false,
                    check: None,
                })
        }
    }));

    platform.on_app_menu_action(Box::new({
        let cx = cx.to_async();
        move |action| {
            if let Some(app) = cx.app.upgrade() {
                app.borrow_mut().update(|cx| cx.dispatch_action(action));
            }
        }
    }));
}

#[cfg(test)]
mod tests {
    use crate::{App, Menu, MenuItem, NoAction};

    #[gpui::test]
    fn app_menu_snapshot(cx: &App) {
        assert!(cx.get_menus().is_none());
        cx.set_menus(
            [Menu::new("App").items([MenuItem::action("Toggle", NoAction).checked(true)])],
        );
        let snapshot = cx.get_menus().unwrap();
        cx.set_menus([]);
        assert!(cx.get_menus().unwrap().is_empty());
        assert_eq!(snapshot[0].name.as_ref(), "App");
        assert!(snapshot[0].items[0].is_checked());
    }

    #[test]
    fn test_menu() {
        let menu = Menu::new("App")
            .items(vec![
                crate::MenuItem::action("Action 1", gpui::NoAction),
                crate::MenuItem::separator(),
            ])
            .disabled(true);

        assert_eq!(menu.name.as_ref(), "App");
        assert_eq!(menu.items.len(), 2);
        assert!(menu.disabled);
    }

    #[test]
    fn test_menu_item_builder() {
        let item = MenuItem::action("Test Action", gpui::NoAction);
        assert_eq!(
            match &item {
                MenuItem::Action { name, .. } => name.as_ref(),
                _ => unreachable!(),
            },
            "Test Action"
        );
        assert!(matches!(
            item,
            MenuItem::Action {
                checked: false,
                disabled: false,
                ..
            }
        ));

        assert!(
            MenuItem::action("Test Action", gpui::NoAction)
                .checked(true)
                .is_checked()
        );
        assert!(
            MenuItem::action("Test Action", gpui::NoAction)
                .disabled(true)
                .is_disabled()
        );

        let submenu = MenuItem::submenu(super::Menu {
            name: "Submenu".into(),
            items: vec![],
            disabled: true,
        });
        assert_eq!(
            match &submenu {
                MenuItem::Submenu(menu) => menu.name.as_ref(),
                _ => unreachable!(),
            },
            "Submenu"
        );
        assert!(!submenu.is_checked());
        assert!(submenu.is_disabled());
    }
}
