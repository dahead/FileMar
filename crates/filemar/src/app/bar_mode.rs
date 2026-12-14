//! Which of its bars and side panes the window shows around the content of its tabs: all that their settings show,
//! or none in full screen with the current tab only (Shift+F11). The layout draws by it, and the keyboard skips what
//! it leaves out (the address bar, the filter, the navigation pane, the preview pane).

use filemar_core::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BarMode {
    /// Every bar and side pane its setting shows.
    All,
    /// Full screen with the current tab only: the content alone.
    None,
}

impl BarMode {
    /// The mode of a window that is (`tab_only`) or is not in full screen with the current tab only.
    pub(super) fn of(tab_only: bool) -> BarMode {
        if tab_only { BarMode::None } else { BarMode::All }
    }

    /// The title bar with the tabs: in full screen (`fullscreen`) only with the setting "Show tabs in full screen".
    pub(super) fn title_bar(self, fullscreen: bool, settings: &Settings) -> bool {
        match self {
            BarMode::All => settings.appearance.fullscreen_show_tabs || !fullscreen,
            BarMode::None => false,
        }
    }

    /// The bars below the title bar: menu, navigation (address and search), filter chips, command and compare bars.
    pub(super) fn tool_bars(self) -> bool {
        match self {
            BarMode::All => true,
            BarMode::None => false,
        }
    }

    /// The navigation pane and the side column (preview, pinned shelf), each as its setting says.
    pub(super) fn side_panes(self) -> bool {
        match self {
            BarMode::All => true,
            BarMode::None => false,
        }
    }

    /// The status bar, as its setting says.
    pub(super) fn status_bar(self) -> bool {
        match self {
            BarMode::All => true,
            BarMode::None => false,
        }
    }
}
