//! User settings (`settings.toml`). Changing state that is not a preference (open tabs, window positions,
//! recent folders) lives in the session instead, see [`crate::session`].

use crate::folder_colors::FolderColors;
use crate::listing::sort::SortOrder;
use crate::paths::PathCase;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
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
}

impl Column {
    pub const ALL: [Column; 9] = [
        Column::Name,
        Column::Modified,
        Column::Type,
        Column::Size,
        Column::Created,
        Column::Accessed,
        Column::Changed,
        Column::Attributes,
        Column::Status,
    ];
    pub const DEFAULT: [Column; 5] = [Column::Name, Column::Modified, Column::Type, Column::Size, Column::Status];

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

/// Reads the column list, leaving out names that are no column (any more).
fn known_columns<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Column>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Known(Column),
        Unknown(serde::de::IgnoredAny),
    }
    let entries = Vec::<Entry>::deserialize(d)?;
    Ok(entries
        .into_iter()
        .filter_map(|e| match e {
            Entry::Known(c) => Some(c),
            Entry::Unknown(_) => None,
        })
        .collect())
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

/// Where a new tab opens (Ctrl+T, the "+" button, "Open in new tab", middle click). Pinned tabs stay in front;
/// a reopened closed tab returns to where it was, a duplicate stands right of its original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewTabPosition {
    /// Right of the current tab (in its group when the new tab belongs to it).
    #[default]
    NextToCurrent,
    /// At the left end, right of the pinned tabs.
    Left,
    /// At the right end.
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // Appearance
    pub theme: Theme,
    /// "" = follow the operating system.
    pub language: String,
    pub renderer: RendererChoice,
    pub reduce_motion: ReduceMotion,
    pub show_hidden: bool,
    pub show_thumbnails: bool,
    /// Thumbnails also for the items of plugins, whose contents are read for them (off: only real files).
    pub plugin_thumbnails: bool,
    /// Algorithm of "Copy hash" and the properties dialog.
    pub hash_algorithm: crate::hash::HashAlgorithm,
    /// How dates and times are shown.
    pub dates: crate::datetime::DateSettings,
    pub large_icon_size: u32,
    /// Icon sizes (zoom) of the other views; large icons use `large_icon_size`.
    pub icon_sizes: IconSizes,
    pub always_show_menu: bool,
    pub fullscreen_show_tabs: bool,

    // File list
    pub default_view: ViewMode,
    pub sort: SortOrder,
    /// "Group by" of the details view.
    pub group_by: crate::listing::group::GroupBy,
    /// "Group by" a plugin's column (`plugin.<plugin id>.<column id>`; empty: none). Wins over `group_by` while
    /// the column exists.
    pub group_by_plugin: String,
    pub column_widths: BTreeMap<String, f32>,
    /// Visible columns of the details view, in display order (Name is always among them). Unknown names are
    /// skipped, so a column filemar no longer has does not cost the other settings.
    #[serde(deserialize_with = "known_columns")]
    pub columns: Vec<Column>,
    /// Plugin columns (`plugin.<plugin id>.<column id>`) the user hid; the others show where the plugin has data.
    pub hidden_plugin_columns: BTreeSet<String>,
    /// Where a plugin column goes: the id of the built-in column it follows ([`Column::id`]). Without an entry (or
    /// when that column is hidden) it goes after the built-in columns.
    pub plugin_column_after: BTreeMap<String, String>,
    /// Last view chosen per folder (path key -> view).
    pub folder_views: BTreeMap<String, ViewMode>,
    pub folder_colors: FolderColors,
    pub search_recursive: bool,
    /// Rows scrolled per mouse wheel notch (1–10).
    pub scroll_lines: u32,
    /// Preview pane right of the list, and its width (0 = default).
    pub show_preview: bool,
    pub preview_width: f32,
    /// The preview pane lets the system's preview handlers show the types they handle (Windows: PDF, Office, mail);
    /// off by default because they start a program per file. Quick look always uses them.
    pub pane_system_previews: bool,

    // Sidebar
    pub show_sidebar: bool,
    pub show_status_bar: bool,
    pub show_command_bar: bool,
    pub favorites: Vec<String>,
    /// Files among the favorites (the navigation pane shows them after the favorite folders; a click opens them).
    pub favorite_files: Vec<String>,
    /// Plugins' nodes among the favorites (API 0.9), with their labels and types.
    pub favorite_nodes: Vec<crate::places::FavoriteNode>,
    pub pinned_folders: Vec<String>,
    /// Entries of Pinned, Favorites and Bookmarks the navigation pane leaves out (Settings → Pinned …).
    pub hidden_places: crate::places::HiddenPlaces,
    /// Order and visibility of the navigation pane's sections.
    pub sidebar_sections: crate::sidebar::SectionLayout,

    // Startup and windows
    pub restore_tabs: bool,
    pub single_instance: bool,
    /// Minimizing a window hides it in the notification area instead of the taskbar.
    pub minimize_to_tray: bool,
    /// Started at sign-in, the windows wait in the notification area.
    pub start_minimized: bool,
    /// Closing the last window leaves filemar running in the background (its icon in the notification area).
    pub keep_running_in_tray: bool,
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
    pub terminal_follows_folder: bool,

    /// The user's own commands (Tools → Custom commands).
    pub custom_commands: Vec<crate::custom_commands::CustomCommand>,

    // Keyboard
    /// Changed shortcuts: command id -> shortcut in GPUI's keystroke notation ("ctrl-shift-t"; "" = none). Others keep
    /// their default.
    pub shortcuts: BTreeMap<String, String>,

    // Plugins
    /// Installed plugins that do not run: plugin id -> why (turned off by the user, or after crashing or hanging
    /// the plugin host). The others run, except plugins that come with filemar.
    pub plugins_off: BTreeMap<String, PluginOff>,
    /// Plugins that come with filemar and that the user turned on (they are off unless the setup turned them on).
    pub plugins_on: BTreeSet<String>,
    /// Look for newer versions of the installed plugins when filemar starts.
    pub check_plugin_updates: bool,
    /// Heartbeat requests (one a second while a plugin's call runs) a plugin may leave unanswered in a row before
    /// the user is asked whether to wait or to turn it off. Only in this file, not in the settings window.
    pub plugin_heartbeat_misses: u32,
    /// The plugins' settings the user changed: plugin id -> setting id -> value (the plugins' defaults otherwise).
    pub plugin_settings: BTreeMap<String, BTreeMap<String, String>>,
    /// Plugin toolbars (`plugin.<plugin id>.<toolbar id>`) the user hid (View → Toolbars).
    pub hidden_plugin_toolbars: BTreeSet<String>,
    /// Plugins' navigation pane sections (`plugin.<plugin id>.<section id>`) the user hid.
    pub hidden_plugin_sections: BTreeSet<String>,
    /// Plugin forms whose "Advanced" part the user left open (`<plugin id>/<dialog title>`).
    pub plugin_forms_advanced: BTreeSet<String>,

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
            plugin_thumbnails: false,
            hash_algorithm: Default::default(),
            dates: Default::default(),
            large_icon_size: 96,
            scroll_lines: 3,
            icon_sizes: IconSizes::default(),
            always_show_menu: false,
            fullscreen_show_tabs: true,
            default_view: ViewMode::Details,
            sort: SortOrder::default(),
            group_by: Default::default(),
            group_by_plugin: String::new(),
            column_widths: BTreeMap::new(),
            columns: Column::DEFAULT.to_vec(),
            folder_views: BTreeMap::new(),
            folder_colors: FolderColors::default(),
            search_recursive: false,
            show_preview: false,
            preview_width: 0.0,
            pane_system_previews: false,
            show_sidebar: true,
            show_status_bar: true,
            show_command_bar: true,
            favorites: Vec::new(),
            favorite_files: Vec::new(),
            favorite_nodes: Vec::new(),
            pinned_folders: Vec::new(),
            hidden_places: Default::default(),
            sidebar_sections: Default::default(),
            restore_tabs: true,
            single_instance: true,
            minimize_to_tray: false,
            start_minimized: false,
            keep_running_in_tray: false,
            confirm_close_tabs: false,
            new_tab_position: NewTabPosition::NextToCurrent,
            tab_title_full_path: false,
            ops_panel_auto_close: true,
            default_shell: String::new(),
            terminal_below: true,
            terminal_follows_folder: false,
            custom_commands: Vec::new(),
            shortcuts: BTreeMap::new(),
            plugins_off: BTreeMap::new(),
            plugins_on: BTreeSet::new(),
            check_plugin_updates: false,
            plugin_heartbeat_misses: 5,
            plugin_settings: BTreeMap::new(),
            hidden_plugin_toolbars: BTreeSet::new(),
            hidden_plugin_sections: BTreeSet::new(),
            plugin_forms_advanced: BTreeSet::new(),
            hidden_plugin_columns: BTreeSet::new(),
            plugin_column_after: BTreeMap::new(),
            check_for_updates: true,
            update_url: String::new(),
            skipped_update: String::new(),
        }
    }
}

/// Why an installed plugin does not run ([`Settings::plugins_off`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginOff {
    /// Turned off by the user.
    User,
    /// It crashed the plugin host.
    Crashed,
    /// It stopped responding and the plugin host was ended.
    Hung,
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
    /// Whether the tray icon is shown: a window may wait in the notification area (minimized there, or filemar kept
    /// running without one). There is no setting of its own, like in Teams, Slack or Discord.
    pub fn tray_icon(&self) -> bool {
        self.minimize_to_tray || self.keep_running_in_tray
    }

    /// Icon size of `view` in points (its zoom).
    pub fn icon_size(&self, view: ViewMode) -> u32 {
        match view {
            ViewMode::Details => self.icon_sizes.details,
            ViewMode::List => self.icon_sizes.list,
            ViewMode::Tiles => self.icon_sizes.tiles,
            ViewMode::MediumIcons => self.icon_sizes.medium,
            ViewMode::LargeIcons => self.large_icon_size,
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
            return Err(crate::i18n::t("This is not a settings file of filemar.").to_owned());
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
    fn the_tray_icon_follows_the_options_that_need_it() {
        let mut s = Settings::default();
        assert!(!s.tray_icon(), "off by default");
        s.start_minimized = true;
        assert!(!s.tray_icon(), "starting minimized brings the icon only for that start");
        s.keep_running_in_tray = true;
        assert!(s.tray_icon());
        s = Settings { minimize_to_tray: true, ..Default::default() };
        assert!(s.tray_icon());
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Settings { theme: Theme::Midnight, show_hidden: true, ..Default::default() };
        s.sort = SortOrder { key: SortKey::Size, descending: true };
        s.folder_colors.set(Path::new("/data"), Some(Rgb(1, 2, 3)));
        s.favorites.push("/home/me".into());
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
        s.favorites.push("/home/me".into());
        s.column_widths.insert("name".into(), 320.0);
        s.shortcuts.insert("new_tab".into(), "ctrl-shift-t".into());
        s.folder_views.insert("/a".into(), ViewMode::Tiles);
        s.folder_views.insert("/b".into(), ViewMode::List);
        s.custom_commands.push(Default::default());
        s.plugins_off.insert("git".into(), PluginOff::User);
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
    fn unknown_columns_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("old.toml");
        std::fs::write(&file, "show_hidden = true\ncolumns = [\"Name\", \"Gone\", \"Size\"]\n").unwrap();
        let (s, dropped) = Settings::import(&file, PathCase::Sensitive).unwrap();
        assert_eq!((s.columns, s.show_hidden, dropped), (vec![Column::Name, Column::Size], true, Vec::new()));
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
