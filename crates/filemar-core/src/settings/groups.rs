//! The sections of the settings record, one struct per area of the app. The record flattens them, so the settings
//! file keeps one flat list of keys; a section only groups the fields in code.

use super::ranges::*;
use crate::columns::{ColumnWidths, Columns};
use crate::folder_colors::FolderColors;
use crate::folder_view::{CLASSIC, Look, SavedView};
use crate::kinds::*;
use crate::sort_order::SortOrder;
use filemar_fs::path::{PathCase, PathKey};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Theme, language, motion and the window's chrome.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: Theme,
    #[serde(rename = "interface_look")]
    pub look: InterfaceLook,
    pub parallax: Parallax,
    pub see_through: SeeThrough,
    #[serde(with = "language_choice")]
    pub language: filemar_i18n::LanguageChoice,
    pub reduce_motion: ReduceMotion,
    /// How dates and times are shown.
    pub dates: filemar_fs::listing::DateSettings,
    pub always_show_menu: bool,
    pub address_bar: AddressBar,
    /// How the file list's context menu is laid out.
    pub context_menu: ContextMenuStyle,
    /// The tab bar stays in full screen (F11).
    pub fullscreen_show_tabs: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            look: InterfaceLook::Flat,
            parallax: Parallax::default(),
            see_through: SeeThrough::default(),
            language: filemar_i18n::LanguageChoice::System,
            reduce_motion: ReduceMotion::Automatic,
            dates: Default::default(),
            always_show_menu: false,
            address_bar: AddressBar::Breadcrumbs,
            context_menu: ContextMenuStyle::Modern,
            fullscreen_show_tabs: true,
        }
    }
}

/// The language choice stored as its code, `""` for the operating system's language.
mod language_choice {
    use filemar_i18n::LanguageChoice;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(choice: &LanguageChoice, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(choice.code())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<LanguageChoice, D::Error> {
        Ok(LanguageChoice::from_code(&String::deserialize(d)?))
    }
}

/// How the file list shows a folder: view, order, columns, icon sizes, what is shown, the looks saved for folders,
/// folder colors and tags.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListPrefs {
    pub default_view: ModeId,
    pub sort: SortOrder,
    /// Folders before or after the files, in every list and view (not part of a folder's saved look).
    pub folder_placement: filemar_fs::listing::FolderPlacement,
    /// "Group by" of the details view.
    pub group_by: filemar_fs::listing::GroupBy,
    /// The details view shades every other row.
    pub alternating_rows: bool,
    /// Visible columns of the details view, in display order.
    pub columns: Columns,
    pub column_widths: ColumnWidths,
    /// Icon sizes (zoom) of the classic views; stored as the settings `icon_sizes` and `large_icon_size`.
    #[serde(flatten)]
    pub icon_sizes: IconSizes,
    /// Rows scrolled per mouse wheel notch.
    pub scroll_lines: ScrollLines,
    pub show_hidden: bool,
    /// Shows the entries a folder lists a second time (a fault of its file system), which are left out otherwise.
    pub show_duplicate_entries: bool,
    pub show_thumbnails: bool,
    /// The smallest icon size at which the details, list and columns views show thumbnails.
    pub row_thumbnail_min: RowThumbnailMin,
    /// Makes the thumbnails of all files of a shown folder, not only of the ones in view (off at first: it costs
    /// computing time, disk reads and room in the thumbnail cache for files that may never be looked at).
    pub thumbnails_ahead: bool,
    /// The looks the user saved for folders (path key -> entry, `crate::folder_view`); every other folder shows the
    /// look of the tab browsing into it.
    pub saved_views: BTreeMap<PathKey, SavedView>,
    /// Folders with a saved look at most (the ones saved longest ago go first).
    pub max_folder_views: usize,
    pub folder_colors: FolderColors,
    /// The tag list in display order (`tags`); `None` until the UI first starts, which fills in the default tags
    /// (Important, To do, Waiting, Done, Work, Private, Archive) in the UI language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<crate::tags::TagList>,
    /// The bound of the folders named like archives remembered as real folders (only in the file, no dialog).
    pub max_learned_folders: LearnedFolders,
    /// How long a folder read may stay silent before the list says the drive does not respond (only in the file).
    pub drive_timeout_secs: DriveTimeout,
}

impl Default for ListPrefs {
    fn default() -> Self {
        Self {
            default_view: ClassicMode::Details.id(),
            sort: SortOrder::default(),
            folder_placement: Default::default(),
            group_by: Default::default(),
            alternating_rows: false,
            columns: Columns::default(),
            column_widths: ColumnWidths::default(),
            icon_sizes: IconSizes::default(),
            scroll_lines: ScrollLines::new(3),
            show_hidden: false,
            show_duplicate_entries: false,
            show_thumbnails: false,
            row_thumbnail_min: RowThumbnailMin::default(),
            thumbnails_ahead: false,
            saved_views: BTreeMap::new(),
            max_folder_views: crate::folder_view::DEFAULT_MAX_FOLDER_VIEWS,
            folder_colors: FolderColors::default(),
            tags: None,
            max_learned_folders: LearnedFolders::default(),
            drive_timeout_secs: DriveTimeout::default(),
        }
    }
}

impl ListPrefs {
    /// The look a new tab starts with.
    pub fn default_look(&self) -> Look {
        let mut look = Look { view: self.default_view, sort: self.sort, group_by: self.group_by, ..Look::default() };
        CLASSIC.change(&mut look.views, |c| {
            if let Some(zoom) = self.icon_size(self.default_view) {
                c.zoom = zoom;
            }
            c.columns.clone_from(&self.columns);
            c.widths.clone_from(&self.column_widths);
        });
        look
    }

    /// Replaces every stored mode by `known(mode)`: a mode no registered view shows (written by a later version, or of
    /// a view that is gone) becomes the one `known` gives instead. Called on every settings value read from a file.
    pub fn map_modes(&mut self, known: impl Fn(ModeId) -> ModeId) {
        self.default_view = known(self.default_view);
        let unknown: Vec<PathKey> = self
            .saved_views
            .iter()
            .filter(|(_, v)| known(v.look.view) != v.look.view)
            .map(|(k, _)| k.clone())
            .collect();
        for key in unknown {
            let Some(saved) = self.saved_views.get(&key) else { continue };
            let view = known(saved.look.view);
            let zoom = self.icon_size(view);
            if let Some(saved) = self.saved_views.get_mut(&key) {
                saved.look.view = view;
                if let Some(zoom) = zoom {
                    CLASSIC.change(&mut saved.look.views, |c| c.zoom = zoom);
                }
            }
        }
    }

    /// The look the user saved for `folder` (`None`: the folder shows the look of the tab browsing into it).
    pub fn saved_look(&self, folder: &Path, case: PathCase) -> Option<&Look> {
        if self.saved_views.is_empty() {
            return None;
        }
        self.saved_views.get(&case.path_key(folder)).map(|v| &v.look)
    }

    /// Saves `look` as the look of `folder`.
    pub fn save_look(&mut self, folder: &Path, case: PathCase, look: Look) {
        let used = self.saved_views.values().map(|e| e.used).max().unwrap_or(0) + 1;
        self.saved_views.insert(case.path_key(folder), SavedView { look, used });
        self.trim_folder_views();
    }

    /// Forgets the saved look of `folder`; false when it had none.
    pub fn forget_look(&mut self, folder: &Path, case: PathCase) -> bool {
        self.saved_views.remove(&case.path_key(folder)).is_some()
    }

    /// Forgets every saved look.
    pub fn forget_looks(&mut self) {
        self.saved_views.clear();
    }

    /// Drops the entries saved longest ago until at most `max_folder_views` are left.
    pub fn trim_folder_views(&mut self) {
        while self.saved_views.len() > self.max_folder_views.max(1) {
            let oldest = self.saved_views.iter().min_by_key(|(_, e)| e.used).map(|(k, _)| k.clone());
            match oldest {
                Some(key) => _ = self.saved_views.remove(&key),
                None => break,
            }
        }
    }

    /// Icon size of `view` in points (its zoom); `None` for a view without icon sizes (not a classic one).
    pub fn icon_size(&self, view: ModeId) -> Option<u32> {
        view.classic().map(|mode| self.icon_sizes.get(mode))
    }
}

/// Searching and comparing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchPrefs {
    /// The search box of a new tab searches subfolders too instead of filtering the folder.
    pub search_recursive: bool,
    /// Where a search shows its results; stored as the bool `search_new_tab`.
    #[serde(rename = "search_new_tab", with = "crate::kinds::new_tab_flag")]
    pub results_in: ResultsIn,
    /// The saved searches in the navigation pane's order (`saved_search`).
    pub saved_searches: Vec<filemar_fs::search::SavedSearch>,
    /// How "Compare the two lists" tells files apart.
    pub compare: filemar_fs::compare::CompareOptions,
    /// While comparing, opening a subfolder (or the parent) in one list does the same in the other.
    pub compare_navigate_together: bool,
}

impl Default for SearchPrefs {
    fn default() -> Self {
        Self {
            search_recursive: true,
            results_in: ResultsIn::CurrentTab,
            saved_searches: Vec::new(),
            compare: Default::default(),
            compare_navigate_together: true,
        }
    }
}

/// The panes around the list: preview pane, shelf, navigation pane, status bar and command bar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// Preview pane right of the list, and the width of the right column it shares with the pinned shelf.
    pub show_preview: bool,
    #[serde(with = "super::ranges::pane_size")]
    pub preview_width: Option<PaneSize>,
    /// Zoom factor of the preview pane's text (Ctrl+mouse wheel over it).
    pub preview_zoom: PaneZoom,
    /// The preview pane lets the system's preview handlers show the types they handle (Windows: PDF, Office, mail);
    /// off by default because they start a program per file. Quick look always uses them.
    pub pane_system_previews: bool,
    /// The shelf is pinned as a panel in the right column (below the preview pane), instead of opening as a flyout
    /// from its command bar button; and the panel's height while the preview pane is shown too.
    pub shelf_pinned: bool,
    #[serde(with = "super::ranges::pane_size")]
    pub shelf_height: Option<PaneSize>,
    pub show_sidebar: bool,
    /// Zoom factor of the navigation pane (Ctrl+mouse wheel over it, Ctrl+Plus / Ctrl+Minus while it has the
    /// keyboard).
    pub sidebar_zoom: PaneZoom,
    pub show_status_bar: bool,
    pub show_command_bar: bool,
    /// The groups of the command bar the user hid.
    pub toolbar: crate::toolbar::ToolbarLayout,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            show_preview: false,
            preview_width: None,
            preview_zoom: PaneZoom::default(),
            pane_system_previews: false,
            shelf_pinned: false,
            shelf_height: None,
            show_sidebar: true,
            sidebar_zoom: PaneZoom::default(),
            show_status_bar: true,
            show_command_bar: true,
            toolbar: crate::toolbar::ToolbarLayout::default(),
        }
    }
}

/// The navigation pane's favorites and sections.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NavPrefs {
    /// The favorite folders and files, in the navigation pane's order, and the ones the pane leaves out (kept in
    /// the list; Settings → Favorites): the keys `favorites` and `hidden_favorites`.
    #[serde(flatten)]
    pub favorites: crate::navigation::FavoriteList,
    /// Order and visibility of the navigation pane's sections.
    pub sidebar_sections: crate::navigation::SectionLayout,
}

/// Startup, windows, tabs and the questions before closing or deleting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowPrefs {
    pub restore_tabs: bool,
    pub single_instance: bool,
    /// filemar keeps running in the background with its icon in the notification area: closing the last window
    /// leaves it running, and started at sign-in its windows wait there.
    pub run_in_background: bool,
    /// Ask before deleting permanently (Shift+Del, deleting in the trash, emptying it); moving to the trash never asks.
    pub confirm_delete_permanently: bool,
    /// Ask before closing three or more tabs at once (close other tabs, tabs to the right, close group).
    pub confirm_close_tabs: bool,
    /// Where new tabs open.
    pub new_tab_position: NewTabPosition,
    /// Tab titles show the folder's full path instead of its name (shortened in the middle when it does not fit).
    pub tab_title_full_path: bool,
    /// A finished file operation's card goes away by itself 5 s after it ended (not after errors).
    pub ops_panel_auto_close: bool,
}

impl Default for WindowPrefs {
    fn default() -> Self {
        Self {
            restore_tabs: true,
            single_instance: false,
            run_in_background: false,
            confirm_delete_permanently: true,
            confirm_close_tabs: false,
            new_tab_position: NewTabPosition::Right,
            tab_title_full_path: true,
            ops_panel_auto_close: true,
        }
    }
}

impl WindowPrefs {
    /// Whether the tray icon is shown: while filemar keeps running in the background. There is no setting of its
    /// own, like in Teams, Slack or Discord.
    pub fn tray_icon(&self) -> bool {
        self.run_in_background
    }
}

/// The terminal and its shells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalPrefs {
    /// `None`: the platform's default shell; stored as `""`.
    #[serde(with = "crate::launch::shell_choice")]
    pub default_shell: Option<crate::launch::ShellId>,
    /// Where a tab's first terminal opens; stored as the bool `terminal_below`.
    #[serde(rename = "terminal_below", with = "crate::kinds::below_flag")]
    pub placement: TerminalPlacement,
    /// The user's own shells, offered after the detected ones.
    pub custom_shells: Vec<crate::launch::CustomShell>,
    /// A window that shows only shell tabs (both halves of a split view) leaves out every bar but the tab bar and
    /// the side panes; off, shell tabs keep the bars like folder tabs.
    pub shell_tabs_without_bars: bool,
}

impl Default for TerminalPrefs {
    fn default() -> Self {
        Self {
            default_shell: None,
            placement: TerminalPlacement::Below,
            custom_shells: Vec::new(),
            shell_tabs_without_bars: true,
        }
    }
}

/// The user's own commands and programs, the cloud section, the hash algorithm and the batch rename presets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolPrefs {
    /// The user's own commands (Tools → Custom commands).
    pub custom_commands: Vec<crate::custom_commands::CustomCommand>,
    /// The programs "Open with ▸" offers for folders (other file managers, terminals, editors).
    pub folder_apps: Vec<crate::folder_apps::FolderApp>,
    /// Cloud section and rsync pairs (phase 27).
    pub cloud: crate::cloud::CloudSettings,
    /// Algorithm of "Copy hash" and the properties dialog.
    pub hash_algorithm: filemar_fs::usage::HashAlgorithm,
    /// The batch rename dialog offers the presets that come with filemar besides the user's own.
    pub show_builtin_rename_presets: bool,
}

impl Default for ToolPrefs {
    fn default() -> Self {
        Self {
            custom_commands: Vec::new(),
            folder_apps: Vec::new(),
            cloud: crate::cloud::CloudSettings::default(),
            hash_algorithm: filemar_fs::usage::HashAlgorithm::default(),
            show_builtin_rename_presets: true,
        }
    }
}

/// The update check.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatePrefs {
    pub check_for_updates: bool,
    /// The user's update sources (shares or web folders holding a manifest), checked besides GitHub.
    #[serde(rename = "update_url")]
    pub sources: UpdateSources,
    /// The version the user chose to skip (automatic checks do not offer it); stored as its text, `""` for none.
    #[serde(with = "crate::store::text::optional")]
    pub skipped_update: Option<crate::update::Version>,
}

impl Default for UpdatePrefs {
    fn default() -> Self {
        Self { check_for_updates: true, sources: UpdateSources::default(), skipped_update: None }
    }
}

/// The user's update sources in order, without empty entries and duplicates (letter case ignored); one text in the
/// file, the sources separated by `; `.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct UpdateSources(Vec<crate::update::UpdateSource>);

impl UpdateSources {
    /// The sources as one text, separated by `; ` (as the file and the settings dialog show them).
    pub fn text(&self) -> String {
        self.0.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")
    }
}

impl std::ops::Deref for UpdateSources {
    type Target = [crate::update::UpdateSource];

    fn deref(&self) -> &[crate::update::UpdateSource] {
        &self.0
    }
}

/// Splits a text at `;` and line breaks.
impl From<String> for UpdateSources {
    fn from(text: String) -> Self {
        let mut texts: Vec<&str> = Vec::new();
        for source in text.split([';', '\n', '\r']).map(str::trim).filter(|s| !s.is_empty()) {
            if !texts.iter().any(|s| s.eq_ignore_ascii_case(source)) {
                texts.push(source);
            }
        }
        UpdateSources(texts.into_iter().map(crate::update::UpdateSource::parse).collect())
    }
}

impl From<UpdateSources> for String {
    fn from(sources: UpdateSources) -> Self {
        sources.text()
    }
}
