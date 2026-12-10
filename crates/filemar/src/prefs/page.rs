//! The settings window's pages, the sections other windows open it at, and where it opens: a page or a section.

use filemar_core::navigation::SidebarSection;
use filemar_i18n::{t, tr_mark};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    General,
    /// Theme, menu bar, address bar, the panes.
    Appearance,
    /// Items, search, the programs that open folders.
    Files,
    /// The default view, icon size, scrolling, sorting, the details view's columns, the date format.
    View,
    /// The settings of the special views (first-person view, platformer).
    SpecialViews,
    /// The navigation pane's sections, the favorites and the tag list ("Manage …" in a section's header menu and
    /// "Edit tags…" open it at their section).
    Navigation,
    /// The Cloud section's providers and accounts, rsync.
    Cloud,
    Shell,
    /// Tabs, tab groups, instances.
    Windows,
    Shortcuts,
    Commands,
    /// Settings for experts: motion and rendering.
    Expert,
    /// Exporting and importing the settings, the settings folder.
    Settings,
    /// The update's state, the automatic checks and the update sources.
    Updates,
    /// Version, platform and renderer.
    About,
}

impl Page {
    pub(crate) const ALL: [Page; 15] = [
        Page::General,
        Page::Appearance,
        Page::Files,
        Page::View,
        Page::SpecialViews,
        Page::Navigation,
        Page::Cloud,
        Page::Windows,
        Page::Shell,
        Page::Commands,
        Page::Shortcuts,
        Page::Expert,
        Page::Settings,
        Page::Updates,
        Page::About,
    ];

    pub(crate) fn title(self) -> &'static str {
        t(match self {
            Page::General => tr_mark!("prefs.general"),
            Page::Appearance => tr_mark!("prefs.appearance"),
            Page::Files => tr_mark!("prefs.files_folders"),
            Page::View => tr_mark!("common.view"),
            Page::SpecialViews => tr_mark!("prefs.special_views"),
            Page::Navigation => tr_mark!("common.navigation_pane"),
            Page::Cloud => tr_mark!("prefs.cloud"),
            Page::Shell => tr_mark!("common.shell"),
            Page::Windows => tr_mark!("prefs.windows_tabs"),
            Page::Commands => tr_mark!("common.custom_commands"),
            Page::Shortcuts => tr_mark!("common.keyboard_shortcuts"),
            Page::Updates => tr_mark!("prefs.updates"),
            Page::Expert => tr_mark!("prefs.expert"),
            Page::Settings => tr_mark!("prefs.settings"),
            Page::About => tr_mark!("common.about_filemar"),
        })
    }
}

/// A section of a settings page that other windows open the settings at ("Manage …" in a navigation pane section's
/// header menu, "Edit tags…").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    Favorites,
    Tags,
    SavedSearches,
}

impl SettingsSection {
    /// The page the section is on.
    pub(crate) fn page(self) -> Page {
        match self {
            SettingsSection::Favorites | SettingsSection::Tags | SettingsSection::SavedSearches => Page::Navigation,
        }
    }

    /// Its heading (message id).
    pub(crate) fn title(self) -> &'static str {
        match self {
            SettingsSection::Favorites => tr_mark!("common.favorites"),
            SettingsSection::Tags => tr_mark!("common.tags"),
            SettingsSection::SavedSearches => tr_mark!("common.saved_searches"),
        }
    }

    /// The section that manages the list of a navigation pane section.
    pub(crate) fn managing(section: SidebarSection) -> Option<SettingsSection> {
        match section {
            SidebarSection::Favorites => Some(SettingsSection::Favorites),
            SidebarSection::Tags => Some(SettingsSection::Tags),
            SidebarSection::SavedSearches => Some(SettingsSection::SavedSearches),
            SidebarSection::QuickAccess | SidebarSection::Cloud | SidebarSection::Drives | SidebarSection::Network => {
                None
            }
        }
    }
}

/// Where the settings open: at the top of a page, or scrolled to a section of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsAt {
    Page(Page),
    Section(SettingsSection),
}

impl SettingsAt {
    pub(crate) fn page(self) -> Page {
        match self {
            SettingsAt::Page(page) => page,
            SettingsAt::Section(section) => section.page(),
        }
    }

    /// The section to scroll to.
    pub(crate) fn section(self) -> Option<SettingsSection> {
        match self {
            SettingsAt::Page(_) => None,
            SettingsAt::Section(section) => Some(section),
        }
    }
}

impl From<Page> for SettingsAt {
    fn from(page: Page) -> Self {
        SettingsAt::Page(page)
    }
}

impl From<SettingsSection> for SettingsAt {
    fn from(section: SettingsSection) -> Self {
        SettingsAt::Section(section)
    }
}
