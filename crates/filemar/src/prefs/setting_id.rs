//! The settings window's rows by the setting they change: a switch's element id comes from its setting, not from its
//! translated label, so it stays the same in every language and while searching.

use filemar_core::settings::ViewId;
use gpui::{ElementId, SharedString};
use std::sync::Arc;

/// A setting of filemar's own pages that is switched on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppSetting {
    RestoreTabs,
    Autostart,
    DefaultFileManager,
    RunInBackground,
    AlwaysShowMenuBar,
    ConfirmCloseTabs,
    FullScreenTabs,
    TabTitleFullPath,
    SingleInstance,
    ConfirmDeletePermanently,
    CloseFinishedCards,
    SearchSubfolders,
    AlternatingRows,
    Sidebar,
    PreviewPane,
    SystemPreviews,
    CommandBar,
    StatusBar,
    DateSeconds,
    CheckForUpdates,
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
