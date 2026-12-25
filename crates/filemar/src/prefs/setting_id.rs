//! The settings window's rows by the setting they change: a switch's or drop-down's element id, and the key of its
//! open menu, come from its setting, not from its translated label, so they stay the same in every language and
//! while searching, and two settings with the same label stay apart.

use filemar_core::session::GroupId;
use filemar_core::settings::ViewId;
use gpui::{ElementId, SharedString};
use std::sync::Arc;

/// A setting of filemar's own pages: a switch or a drop-down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppSetting {
    RestoreTabs,
    Autostart,
    DefaultFileManager,
    RunInBackground,
    AlwaysShowMenuBar,
    FloatingMode,
    FloatingMaterial,
    ConfirmCloseTabs,
    FullScreenTabs,
    TabTitleFullPath,
    SingleInstance,
    ConfirmDeletePermanently,
    CloseFinishedCards,
    SearchSubfolders,
    AlternatingRows,
    RowThumbnailMin,
    Sidebar,
    PreviewPane,
    SystemPreviews,
    CommandBar,
    StatusBar,
    DateSeconds,
    CheckForUpdates,
    SearchResultsIn,
    DefaultView,
    SortColumn,
    SortDirection,
    FolderPlacement,
    GroupBy,
    DefaultShell,
    TerminalPlacement,
    ShellTabsWithoutBars,
    DateFormat,
    Language,
    AddressBar,
    ContextMenuStyle,
    BuiltinRenamePresets,
    ReduceMotion,
    MaxFolderViews,
    NewTabPosition,
    /// The window whose tab groups the Tab groups page shows.
    GroupsWindow,
}

/// Which of a view's settings rows: its section of the Special views page or its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewPart {
    Page,
    Keys,
}

/// A row a view puts on a settings page: the `row`th of its part (a view's rows come in a fixed order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ViewSetting {
    pub(crate) view: ViewId,
    pub(crate) part: ViewPart,
    pub(crate) row: u16,
}

/// A setting row of the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingId {
    App(AppSetting),
    View(ViewSetting),
}

impl From<AppSetting> for SettingId {
    fn from(setting: AppSetting) -> Self {
        SettingId::App(setting)
    }
}

impl From<SettingId> for ElementId {
    fn from(id: SettingId) -> Self {
        match id {
            SettingId::App(setting) => ElementId::NamedInteger("setting".into(), setting as u64),
            SettingId::View(ViewSetting { view, part, row }) => {
                let part = match part {
                    ViewPart::Page => "page",
                    ViewPart::Keys => "keys",
                };
                let row = ElementId::NamedInteger(SharedString::new_static(view.as_str()), u64::from(row));
                ElementId::NamedChild(Arc::new(row), part.into())
            }
        }
    }
}

/// The drop-downs and menu buttons of the settings window, one of them open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsMenu {
    /// The drop-down of a setting row.
    Setting(SettingId),
    /// The "Move to window" menu of a tab group.
    MoveGroup(GroupId),
}

impl From<SettingsMenu> for ElementId {
    fn from(menu: SettingsMenu) -> Self {
        match menu {
            SettingsMenu::Setting(id) => id.into(),
            SettingsMenu::MoveGroup(group) => ElementId::Name(format!("move-{group}").into()),
        }
    }
}
