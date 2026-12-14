//! Which of its bars and side panes the window shows around the content of its tabs: all that their settings show;
//! only the title bar with the tabs while every shown tab is a shell tab and the setting "Shell tabs without bars" is
//! on (the menu bar only once Alt opens it); or
//! none in full screen with the current tab only (Shift+F11). The layout draws by it, and the keyboard skips what it
//! leaves out (the address bar, the filter, the navigation pane, the preview pane).

use crate::tabs::TabKind;
use filemar_core::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BarMode {
    /// Every bar and side pane its setting shows.
    All,
    /// Shells only (the active tab and the other half of its split view are shell tabs, and the setting "Shell tabs
    /// without bars" is on): the title bar with the tabs, which also moves the window, and the shells below it.
    TabBar,
    /// Full screen with the current tab only: the content alone.
    None,
}

impl BarMode {
    /// The mode of a window that is (`tab_only`) or is not in full screen with the current tab only, showing tabs of
    /// the kinds `shown` (the active tab and the other half of its split view); `shell_tabs_without_bars`: the
    /// setting of that name.
    pub(super) fn of(
        tab_only: bool,
        shell_tabs_without_bars: bool,
        mut shown: impl Iterator<Item = TabKind>,
    ) -> BarMode {
        if tab_only {
            BarMode::None
        } else if shell_tabs_without_bars && shown.all(|kind| kind == TabKind::Shells) {
            BarMode::TabBar
        } else {
            BarMode::All
        }
    }

    /// The title bar with the tabs: in full screen (`fullscreen`) only with the setting "Show tabs in full screen".
    pub(super) fn title_bar(self, fullscreen: bool, settings: &Settings) -> bool {
        match self {
            BarMode::All | BarMode::TabBar => settings.appearance.fullscreen_show_tabs || !fullscreen,
            BarMode::None => false,
        }
    }

    /// The menu bar, `opened` with Alt alone or F10: with only the tabs shown not even with the setting "Always show
    /// menu bar" (`always`).
    pub(super) fn menu_bar(self, opened: bool, always: bool) -> bool {
        match self {
            BarMode::All => always || opened,
            BarMode::TabBar => opened,
            BarMode::None => false,
        }
    }

    /// The bars below the title bar and the menu bar: navigation (address and search), filter chips, command and
    /// compare bars.
    pub(super) fn tool_bars(self) -> bool {
        match self {
            BarMode::All => true,
            BarMode::TabBar | BarMode::None => false,
        }
    }

    /// The navigation pane and the side column (preview, pinned shelf), each as its setting says.
    pub(super) fn side_panes(self) -> bool {
        match self {
            BarMode::All => true,
            BarMode::TabBar | BarMode::None => false,
        }
    }

    /// The status bar, as its setting says.
    pub(super) fn status_bar(self) -> bool {
        match self {
            BarMode::All => true,
            BarMode::TabBar | BarMode::None => false,
        }
    }
}
