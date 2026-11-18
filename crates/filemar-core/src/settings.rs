//! User settings (`settings.toml`). Changing state that is not a preference (open tabs, window positions,
//! recent folders) lives in the session instead, see [`crate::session`].

use crate::folder_colors::FolderColors;
use crate::listing::sort::SortOrder;
use crate::paths::PathCase;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Folders whose own view is remembered at most ([`Settings::set_folder_view`]).
pub const MAX_FOLDER_VIEWS: usize = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ViewMode {
    #[default]
    Details,
    List,
    Tiles,
    MediumIcons,
    LargeIcons,
    /// The 3D landscape (core `scape`).
    Landscape,
}

/// A column of the details view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Column {
    Name,
    Modified,
    Type,
    Size,
    Created,
    /// Last access.
    Accessed,
    /// Last metadata change (Linux `ctime`, Windows `ChangeTime`).
    Changed,
    Attributes,
    /// Cloud sync state (OneDrive); shown only in cloud folders.
    Status,
    /// Folder of a search result (relative to the searched folder); shown only for search results.
    Folder,
    /// First matching line of a full-text search result; shown only for those results.
    Match,
    /// Width × height of images (read from their headers).
    Dimensions,
    /// Playing time of audio and video files (read from their headers).
    Duration,
    /// The mark of "Compare the two lists"; shown only while comparing.
    Compare,
    /// The item's tags (`crate::tags`) as color dots and names.
    Tags,
}

impl Column {
    pub const ALL: [Column; 12] = [
        Column::Name,
        Column::Type,
        Column::Size,
        Column::Attributes,
        Column::Tags,
        Column::Modified,
        Column::Created,
        Column::Accessed,
        Column::Changed,
        Column::Dimensions,
        Column::Duration,
        Column::Status,
    ];
    pub const DEFAULT: [Column; 5] = [Column::Name, Column::Modified, Column::Type, Column::Size, Column::Status];

    /// The kind of column, by which menus and the settings group them in [`Column::ALL`]'s order: 0 the file's own
    /// columns (name, type, size, attributes, tags; the search columns too), 1 the dates, 2 media (read from the
    /// file's contents), 3 the cloud sync state.
    pub fn group(self) -> u8 {
        match self {
            Column::Name
            | Column::Type
            | Column::Size
            | Column::Attributes
            | Column::Tags
            | Column::Folder
            | Column::Match
            | Column::Compare => 0,
            Column::Modified | Column::Created | Column::Accessed | Column::Changed => 1,
            Column::Dimensions | Column::Duration => 2,
            Column::Status => 3,
        }
    }

    /// Key in [`Settings::column_widths`].
    pub fn id(self) -> &'static str {
        match self {
            Column::Name => "name",
            Column::Modified => "modified",
            Column::Type => "type",
            Column::Size => "size",
            Column::Created => "created",
            Column::Accessed => "accessed",
            Column::Changed => "changed",
            Column::Attributes => "attributes",
            Column::Status => "status",
            Column::Folder => "folder",
            Column::Match => "match",
            Column::Dimensions => "dimensions",
            Column::Duration => "duration",
            Column::Compare => "compare",
            Column::Tags => "tags",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
    Graphite,
    Midnight,
    Slate,
    Sand,
    Sage,
    Cyberpunk,
    Neon,
    Miami,
}

impl Theme {
    pub const ALL: [Theme; 11] = [
        Theme::System,
        Theme::Light,
        Theme::Dark,
        Theme::Graphite,
        Theme::Midnight,
        Theme::Slate,
        Theme::Sand,
        Theme::Sage,
        Theme::Cyberpunk,
        Theme::Neon,
        Theme::Miami,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RendererChoice {
    /// CPU first, switch to the GPU if a real one is found.
    #[default]
    Automatic,
    Cpu,
    Gpu,
}

/// Reduced motion: skip functional animations (tab sliding, collapsing groups) and jump to the end state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReduceMotion {
    /// On when the CPU renderer runs on a machine without a real GPU (VM, remote desktop).
    #[default]
    Automatic,
    On,
    Off,
}

/// How the address bar shows the folder; a click on it turns it into a text field in both styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddressBar {
    /// One button per folder of the path, each with a menu of its subfolders.
    #[default]
    Breadcrumbs,
    /// The path as text, like a classic address bar.
    Path,
}

/// Where a new tab opens (Ctrl+T, the "+" button, "Open in new tab", middle click). Pinned tabs stay in front;
/// a reopened closed tab returns to where it was, a duplicate stands right of its original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewTabPosition {
    /// Right of the current tab (in its group when the new tab belongs to it).
    NextToCurrent,
    /// At the left end, right of the pinned tabs.
    Left,
    /// At the right end.
    #[default]
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // Appearance
    pub theme: Theme,
    /// "" = follow the operating system.
    pub language: String,
    /// No UI and no effect: GPUI picks the graphics adapter itself (wgpu on Linux, the first Direct3D 11
    /// adapter on Windows) and offers no choice.
    pub renderer: RendererChoice,
    pub reduce_motion: ReduceMotion,
    pub show_hidden: bool,
    pub show_thumbnails: bool,
    /// Algorithm of "Copy hash" and the properties dialog.
    pub hash_algorithm: crate::hash::HashAlgorithm,
    /// How dates and times are shown.
    pub dates: crate::datetime::DateSettings,
    pub large_icon_size: u32,
    /// Icon sizes (zoom) of the other views; large icons use `large_icon_size`.
    pub icon_sizes: IconSizes,
    pub always_show_menu: bool,
    pub address_bar: AddressBar,
    /// The tab bar stays in full screen (F11).
    pub fullscreen_show_tabs: bool,

    // File list
    pub default_view: ViewMode,
    pub sort: SortOrder,
    /// "Group by" of the details view.
    pub group_by: crate::listing::group::GroupBy,
    pub column_widths: BTreeMap<String, f32>,
    /// Visible columns of the details view, in display order (Name is always among them).
    pub columns: Vec<Column>,
    /// Last view chosen per folder (path key -> view).
    pub folder_views: BTreeMap<String, ViewMode>,
    pub folder_colors: FolderColors,
    /// The tag list in display order (`tags`); `None` until the UI first starts, which fills in Finder's seven color
    /// tags in the UI language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<crate::tags::TagDef>>,
    /// The search box of a new tab searches subfolders too instead of filtering the folder.
    pub search_recursive: bool,
    /// A search shows its results in a new tab instead of the current one.
    pub search_new_tab: bool,
    /// How "Compare the two lists" tells files apart.
    pub compare: crate::compare::CompareOptions,
    /// While comparing, opening a subfolder (or the parent) in one list does the same in the other.
    pub compare_navigate_together: bool,
    /// Rows scrolled per mouse wheel notch (1–10).
    pub scroll_lines: u32,
    /// Preview pane right of the list, and its width (0 = default).
    pub show_preview: bool,
    pub preview_width: f32,
    /// Zoom factor of the preview pane's text (Ctrl+mouse wheel over it; `zoom::PANE_ZOOMS`).
    pub preview_zoom: f32,
    /// The preview pane lets the system's preview handlers show the types they handle (Windows: PDF, Office, mail);
    /// off by default because they start a program per file. Quick look always uses them.
    pub pane_system_previews: bool,

    // Sidebar
    pub show_sidebar: bool,
    /// Zoom factor of the navigation pane (Ctrl+mouse wheel over it, Ctrl+Plus / Ctrl+Minus while it has the
    /// keyboard; `zoom::PANE_ZOOMS`).
    pub sidebar_zoom: f32,
    pub show_status_bar: bool,
    pub show_command_bar: bool,
    /// The favorite folders and files, in the navigation pane's order.
    pub favorites: Vec<crate::places::Favorite>,
    /// Favorites the navigation pane leaves out (kept in the list; Settings → Favorites).
    pub hidden_favorites: Vec<String>,
    /// Order and visibility of the navigation pane's sections.
    pub sidebar_sections: crate::sidebar::SectionLayout,

    // Startup and windows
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

    // Terminal
    /// Shell id as detected by the platform layer ("" = platform default).
    pub default_shell: String,
    pub terminal_below: bool,
    /// The user's own shells, offered after the detected ones.
    pub custom_shells: Vec<crate::terminal::shell::CustomShell>,

    /// The user's own commands (Tools → Custom commands).
    pub custom_commands: Vec<crate::custom_commands::CustomCommand>,
    /// The programs "Open with ▸" offers for folders (other file managers, terminals, editors).
    pub folder_apps: Vec<crate::folder_apps::FolderApp>,
    /// Cloud section and rsync pairs (phase 27).
    pub cloud: crate::cloud::CloudSettings,

    // Keyboard
    /// Changed shortcuts: command id -> shortcut in GPUI's keystroke notation ("ctrl-shift-t"; "" = none). Others keep
    /// their default.
    pub shortcuts: BTreeMap<String, String>,

    // Updates
    pub check_for_updates: bool,
    pub update_url: String,
    pub skipped_update: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            language: String::new(),
            renderer: RendererChoice::Automatic,
            reduce_motion: ReduceMotion::Automatic,
            show_hidden: false,
            show_thumbnails: false,
            hash_algorithm: Default::default(),
            dates: Default::default(),
            large_icon_size: 96,
            scroll_lines: 3,
            icon_sizes: IconSizes::default(),
            always_show_menu: false,
            address_bar: AddressBar::Breadcrumbs,
            fullscreen_show_tabs: true,
            default_view: ViewMode::Details,
            sort: SortOrder::default(),
            group_by: Default::default(),
            column_widths: BTreeMap::new(),
            columns: Column::DEFAULT.to_vec(),
            folder_views: BTreeMap::new(),
            folder_colors: FolderColors::default(),
            tags: None,
            search_recursive: true,
            search_new_tab: false,
            compare: Default::default(),
            compare_navigate_together: true,
            show_preview: false,
            preview_width: 0.0,
            preview_zoom: 1.0,
            pane_system_previews: false,
            show_sidebar: true,
            sidebar_zoom: 1.0,
            show_status_bar: true,
            show_command_bar: true,
            favorites: Vec::new(),
            hidden_favorites: Vec::new(),
            sidebar_sections: Default::default(),
            restore_tabs: true,
            single_instance: false,
            run_in_background: false,
            confirm_delete_permanently: true,
            confirm_close_tabs: false,
            new_tab_position: NewTabPosition::Right,
            tab_title_full_path: true,
            ops_panel_auto_close: true,
            default_shell: String::new(),
            terminal_below: true,
            custom_shells: Vec::new(),
            custom_commands: Vec::new(),
            folder_apps: Vec::new(),
            cloud: Default::default(),
            shortcuts: BTreeMap::new(),
            check_for_updates: true,
            update_url: String::new(),
            skipped_update: String::new(),
        }
    }
}

/// Zoomed icon size per view (the rows and cells of a view grow with its icons).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconSizes {
    pub details: u32,
    pub list: u32,
    pub tiles: u32,
    pub medium: u32,
}

impl Default for IconSizes {
    fn default() -> Self {
        IconSizes { details: 16, list: 16, tiles: 48, medium: 48 }
    }
}

impl Settings {
    /// Whether the tray icon is shown: while filemar keeps running in the background. There is no setting of its
    /// own, like in Teams, Slack or Discord.
    pub fn tray_icon(&self) -> bool {
        self.run_in_background
    }

    /// Icon size of `view` in points (its zoom).
    pub fn icon_size(&self, view: ViewMode) -> u32 {
        match view {
            ViewMode::Details => self.icon_sizes.details,
            ViewMode::List => self.icon_sizes.list,
            ViewMode::Tiles => self.icon_sizes.tiles,
            ViewMode::MediumIcons => self.icon_sizes.medium,
            ViewMode::LargeIcons => self.large_icon_size,
            ViewMode::Landscape => 0,
        }
    }

    /// Sets the icon size of `view`, limited to its zoom range.
    pub fn set_icon_size(&mut self, view: ViewMode, size: u32) {
        let size = crate::zoom::clamp(view, size);
        match view {
            ViewMode::Details => self.icon_sizes.details = size,
            ViewMode::List => self.icon_sizes.list = size,
            ViewMode::Tiles => self.icon_sizes.tiles = size,
            ViewMode::MediumIcons => self.icon_sizes.medium = size,
            ViewMode::LargeIcons => self.large_icon_size = size,
            ViewMode::Landscape => {}
        }
    }

    /// Loads `settings.toml` from `dir` (defaults if missing). A value this version cannot read – a theme of a
    /// newer version, a typo – costs its own field only; the report names those.
    pub fn load(dir: &Path, case: PathCase) -> (Settings, crate::store::Report) {
        let (s, report) = crate::store::load_reporting::<Settings>(&dir.join(crate::store::SETTINGS_FILE));
        (s.normalized(case), report)
    }

    /// Settings exported with [`Settings::export`]. Unlike [`Settings::load`] a file that is no TOML is an error;
    /// values that cannot be read are left out and named (second part).
    pub fn import(path: &Path, case: PathCase) -> Result<(Settings, Vec<String>), String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        // The exact reason comes from the TOML reader; the value-by-value reader only says "unreadable".
        if let Err(e) = toml::from_str::<toml::Table>(&text) {
            return Err(e.to_string());
        }
        let (s, report) = crate::store::parse::<Settings>(&text, crate::store::Format::Toml);
        if report.unreadable {
            return Err(crate::i18n::t("prefs.not_settings_file_filemar").to_owned());
        }
        Ok((s.normalized(case), report.dropped))
    }

    /// Writes the settings to `path` (a backup the user keeps).
    pub fn export(&self, path: &Path) -> std::io::Result<()> {
        crate::store::save(path, self)
    }

    fn normalized(mut self, case: PathCase) -> Settings {
        self.folder_colors.set_case(case);
        self.large_icon_size = crate::zoom::clamp(ViewMode::LargeIcons, self.large_icon_size);
        self.scroll_lines = self.scroll_lines.clamp(1, 10);
        self.sidebar_zoom = crate::zoom::pane_clamp(self.sidebar_zoom);
        self.preview_zoom = crate::zoom::pane_clamp(self.preview_zoom);
        for view in [ViewMode::Details, ViewMode::List, ViewMode::Tiles, ViewMode::MediumIcons] {
            self.set_icon_size(view, self.icon_size(view));
        }
        // Keeps the first of each column, wherever the duplicates are (the list is a handful long).
        let mut seen: Vec<Column> = Vec::with_capacity(self.columns.len());
        self.columns.retain(|c| {
            !seen.contains(c) && {
                seen.push(*c);
                true
            }
        });
        if !self.columns.contains(&Column::Name) {
            self.columns.insert(0, Column::Name);
        }
        self
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        crate::store::save(&dir.join(crate::store::SETTINGS_FILE), self)
    }

    /// The view for `folder`: the one last chosen there, else `tab_view`, else the default view.
    pub fn view_for(&self, folder: &Path, case: PathCase, tab_view: Option<ViewMode>) -> ViewMode {
        self.folder_views.get(&case.path_key(folder)).copied().or(tab_view).unwrap_or(self.default_view)
    }

    /// Remembers `view` for `folder`. The default view needs no entry, and at most [`MAX_FOLDER_VIEWS`] folders are
    /// kept (beyond that the first in key order goes), so the settings file does not grow with every folder.
    pub fn set_folder_view(&mut self, folder: &Path, case: PathCase, view: ViewMode) {
        let key = case.path_key(folder);
        if view == self.default_view {
            self.folder_views.remove(&key);
            return;
        }
        if self.folder_views.len() >= MAX_FOLDER_VIEWS && !self.folder_views.contains_key(&key) {
            self.folder_views.pop_first();
        }
        self.folder_views.insert(key, view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder_colors::Rgb;
    use crate::listing::sort::SortKey;

    #[test]
    fn all_columns_are_ordered_by_group() {
        assert!(Column::ALL.windows(2).all(|w| w[0].group() <= w[1].group()));
    }

    #[test]
    fn the_tray_icon_follows_running_in_the_background() {
        let mut s = Settings::default();
        assert!(!s.tray_icon(), "off by default");
        s.run_in_background = true;
        assert!(s.tray_icon());
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings { theme: Theme::Midnight, show_hidden: true, ..Default::default() };
        s.sort = SortOrder { key: SortKey::Size, descending: true };
        s.folder_colors.set(Path::new("/data"), Some(Rgb(1, 2, 3)));
        s.favorites.push(crate::places::Favorite::new("/home/me", false));
        s.column_widths.insert("name".into(), 320.0);
        s.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path(), PathCase::Sensitive), (s, Default::default()));
    }

    #[test]
    fn an_unknown_value_keeps_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings { show_hidden: true, language: "de".into(), ..Default::default() };
        s.sort = SortOrder { key: SortKey::Size, descending: true };
        s.folder_colors.set(Path::new("/data"), Some(Rgb(1, 2, 3)));
        s.favorites.push(crate::places::Favorite::new("/home/me", false));
        s.column_widths.insert("name".into(), 320.0);
        s.shortcuts.insert("new_tab".into(), "ctrl-shift-t".into());
        s.folder_views.insert("/a".into(), ViewMode::Tiles);
        s.folder_views.insert("/b".into(), ViewMode::List);
        s.custom_commands.push(Default::default());
        s.save(dir.path()).unwrap();
        let file = dir.path().join(crate::store::SETTINGS_FILE);
        let text = std::fs::read_to_string(&file).unwrap();
        // A theme and a view of a newer version, a wrong type.
        let text = text.replace("theme = \"System\"", "theme = \"Aurora\"").replace("\"List\"", "\"Gallery\"");
        let text = text.replace("show_hidden = true", "show_hidden = \"yes\"");
        assert!(text.contains("Aurora") && text.contains("Gallery") && text.contains("\"yes\""));
        std::fs::write(&file, text).unwrap();

        let (loaded, report) = Settings::load(dir.path(), PathCase::Sensitive);
        s.folder_views.remove("/b");
        s.show_hidden = false;
        assert_eq!(loaded, s);
        assert_eq!(report.dropped, ["folder_views./b", "show_hidden", "theme"]);
        assert!(!report.unreadable && report.copy.is_some_and(|copy| copy.ends_with("settings.bad")));
    }

    #[test]
    fn export_then_import_gives_the_same_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("backup.toml");
        let s = Settings { theme: Theme::Sage, language: "de".into(), ..Default::default() };
        s.export(&file).unwrap();
        assert_eq!(Settings::import(&file, PathCase::Sensitive).unwrap(), (s, Vec::new()));
    }

    #[test]
    fn import_of_a_broken_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("broken.toml");
        std::fs::write(&file, "theme = [").unwrap();
        assert!(Settings::import(&file, PathCase::Sensitive).is_err());
    }

    #[test]
    fn duplicate_columns_keep_the_first() {
        let columns = vec![Column::Name, Column::Size, Column::Name, Column::Modified, Column::Size];
        let s = Settings { columns, ..Settings::default() }.normalized(PathCase::Sensitive);
        assert_eq!(s.columns, [Column::Name, Column::Size, Column::Modified]);
    }

    #[test]
    fn folder_views_stay_bounded_and_skip_the_default() {
        let mut s = Settings::default();
        let case = PathCase::Sensitive;
        s.set_folder_view(Path::new("/a"), case, ViewMode::Tiles);
        s.set_folder_view(Path::new("/a"), case, s.default_view);
        assert!(s.folder_views.is_empty());
        for i in 0..MAX_FOLDER_VIEWS + 5 {
            s.set_folder_view(Path::new(&format!("/f{i}")), case, ViewMode::List);
        }
        assert_eq!(s.folder_views.len(), MAX_FOLDER_VIEWS);
    }

    #[test]
    fn folder_views() {
        let mut s = Settings::default();
        let case = PathCase::Insensitive;
        assert_eq!(s.view_for(Path::new("/x"), case, None), ViewMode::Details);
        assert_eq!(s.view_for(Path::new("/x"), case, Some(ViewMode::List)), ViewMode::List);
        s.set_folder_view(Path::new("/X/"), case, ViewMode::Tiles);
        assert_eq!(s.view_for(Path::new("/x"), case, Some(ViewMode::List)), ViewMode::Tiles);
    }
}
