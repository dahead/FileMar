//! The settings window's pages and the sections other windows open it at.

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
    /// The update's state, the automatic checks and the update sources.
    Updates,
    /// Settings for experts: motion and rendering.
    Expert,
    /// Exporting and importing the settings, the settings folder.
    Settings,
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
        Page::Updates,
        Page::Expert,
        Page::Settings,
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

    /// The page and its section (heading's message id) that manage the list of a navigation pane section.
    pub(crate) fn managing(section: filemar_core::navigation::SidebarSection) -> Option<(Page, &'static str)> {
        use filemar_core::navigation::SidebarSection as S;
        match section {
            S::Favorites => Some((Page::Navigation, FAVORITES_SECTION)),
            S::Tags => Some((Page::Navigation, TAGS_SECTION)),
            S::SavedSearches => Some((Page::Navigation, SAVED_SEARCHES_SECTION)),
            S::QuickAccess | S::Cloud | S::Drives | S::Network => None,
        }
    }
}

/// Message ids of the headings of the favorites and the tag list (the settings open scrolled to them).
pub(crate) const FAVORITES_SECTION: &str = tr_mark!("common.favorites");
pub(crate) const TAGS_SECTION: &str = tr_mark!("common.tags");
pub(crate) const SAVED_SEARCHES_SECTION: &str = tr_mark!("common.saved_searches");
