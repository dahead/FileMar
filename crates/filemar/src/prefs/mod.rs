//! The settings window (Tools → Settings, Ctrl+,): pages on the left, a search box across all pages, changes take
//! effect at once (no OK/Cancel – every setting shows its state and can be switched back). F1 opens it on the
//! keyboard shortcuts page, Help → About on the about page, Help → Check for updates on the updates page. A modal
//! dialog of the window; changes go through the [`Shared`] global, so every window (theme, language, keymap) follows
//! at once.
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

mod about;
mod autostart;
mod backup;
mod cloud;
pub(crate) mod cloud_rsync;
mod custom;
mod custom_shells;
mod dates;
mod favorites;
mod files;
mod folder_apps;
mod fps;
pub(crate) mod groups;
mod icons;
mod pages;
mod plat;
pub(crate) mod rows;
pub(crate) mod saved_searches;
mod sections;
pub(crate) mod shortcuts;
pub(crate) mod tags;
mod theme_card;
pub(crate) mod updates;
mod view;

use crate::shared::Shared;
use crate::widgets::dropdown::DropdownSlot;
use crate::widgets::{InputEvent, TextInput};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle, Subscription, Task,
    Window,
};
use std::rc::Rc;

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
    const ALL: [Page; 15] = [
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

    fn title(self) -> &'static str {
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

pub(crate) enum SettingsEvent {
    Close,
}

/// Results of the settings window's workers.
pub(crate) enum Msg {
    Autostart(Result<bool, String>),
    DefaultFm(Result<bool, String>),
    Backup(backup::Done),
    Favorites(favorites::transfer::Done),
    /// The programs found for "Open with for folders".
    FolderPrograms(Vec<filemar_platform::FolderProgram>),
}

pub(crate) struct SettingsDialog {
    page: Page,
    /// A section (heading's message id) of the page to scroll to at the next drawing.
    anchor: Option<&'static str>,
    search: Entity<TextInput>,
    focus: FocusHandle,
    /// The page list's one Tab stop, on the shown page's entry (Up / Down choose the page).
    nav_focus: FocusHandle,
    menus: DropdownSlot,
    scroll: ScrollHandle,
    shortcuts: shortcuts::Editor,
    groups: groups::GroupsPage,
    custom: custom::CustomPage,
    folder_apps: folder_apps::FolderAppsPage,
    custom_shells: custom_shells::CustomShellsPage,
    backup: backup::Backup,
    favorites: favorites::FavoritesPage,
    /// Opens the saved searches' dialog (set by the window).
    saved_search_host: Option<Rc<dyn saved_searches::SavedSearchHost>>,
    /// The saved search last removed on the Navigation pane page ("Undo").
    saved_removed: Option<saved_searches::Removed>,
    tags: tags::TagsPage,
    /// Renames and deletes tags in the files (set by the window).
    tag_host: Option<Rc<dyn tags::TagHost>>,
    /// Opens the window's rsync pair dialogs (set by the window).
    sync_host: Option<Rc<dyn cloud_rsync::SyncHost>>,
    /// The rsync program field (created when first shown).
    rsync_program: cloud_rsync::ProgramField,
    /// The pattern field of a custom date format (created when first shown).
    date_pattern: dates::PatternField,
    autostart: autostart::OsSwitch,
    default_fm: autostart::OsSwitch,
    /// Size of large icons and scroll speed (created when first shown).
    sliders: Option<files::Sliders>,
    /// The update sources field (created when first shown).
    update_url: Option<(Entity<TextInput>, Subscription)>,
    /// Name of the window's renderer (about page).
    renderer: String,
    group_host: Rc<dyn groups::GroupHost>,
    update_host: Rc<dyn updates::UpdateHost>,
    tx: futures::channel::mpsc::UnboundedSender<Msg>,
    /// Changes typed into fields, applied after a pause (`rows::update_settings_typed`).
    typed: Vec<rows::SettingsChange>,
    typed_flush: Option<Task<()>>,
    _pump: Task<()>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<SettingsEvent> for SettingsDialog {}

/// Opens with the search box focused (on the shortcuts page the window itself, so keys can be recorded at once).
impl Focusable for SettingsDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.page == Page::Shortcuts { self.focus.clone() } else { self.search.read(cx).focus_handle(cx) }
    }
}

impl SettingsDialog {}

impl SettingsDialog {
    /// The settings on `page`. `group_host` gives the tab groups of all windows, `update_host` the update state.
    pub(crate) fn new(
        page: Page,
        renderer: String,
        group_host: Rc<dyn groups::GroupHost>,
        update_host: Rc<dyn updates::UpdateHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, task) = crate::dialogs::pump(cx, Self::apply);
        let search = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t("prefs.find_settings")));
        let sub = cx.subscribe(&search, |this, search, e: &InputEvent, cx| match e {
            InputEvent::Cancel => {
                if search.read(cx).text().is_empty() {
                    cx.emit(SettingsEvent::Close);
                } else {
                    search.update(cx, |s, cx| s.set_text("", cx));
                }
                cx.notify();
            }
            InputEvent::Changed => {
                this.scroll.set_offset(gpui::Point::default());
                cx.notify();
            }
            _ => {}
        });
        // Settings changed elsewhere (menus, another window, an import) show at once.
        let observe = cx.observe_global::<Shared>(|_, cx| cx.notify());
        // What was typed last is not lost when the window closes before the pause.
        let release = cx.on_release(|d, cx| d.flush_typed(cx));
        SettingsDialog {
            page,
            anchor: None,
            search,
            focus: cx.focus_handle(),
            nav_focus: cx.focus_handle().tab_stop(true),
            menus: DropdownSlot::default(),
            scroll: ScrollHandle::new(),
            shortcuts: Default::default(),
            groups: Default::default(),
            custom: Default::default(),
            folder_apps: Default::default(),
            custom_shells: Default::default(),
            backup: Default::default(),
            favorites: Default::default(),
            saved_search_host: None,
            saved_removed: None,
            tags: Default::default(),
            tag_host: None,
            sync_host: None,
            rsync_program: None,
            date_pattern: None,
            autostart: autostart::OsSwitch::autostart(tx.clone()),
            default_fm: autostart::OsSwitch::default_file_manager(tx.clone()),
            sliders: None,
            update_url: None,
            renderer,
            group_host,
            update_host,
            tx,
            typed: Vec::new(),
            typed_flush: None,
            _pump: task,
            _subs: vec![sub, observe, release],
        }
    }

    /// Imported settings replaced the current ones: typed changes still waiting would overwrite them, and fields made
    /// from the old values would show those; both go (the fields are made again from the imported values).
    fn forget_edits(&mut self) {
        self.typed.clear();
        self.typed_flush = None;
        self.date_pattern = None;
        self.update_url = None;
        self.rsync_program = None;
        self.sliders = None;
        self.custom.forget_fields();
        self.custom_shells.forget_fields();
        self.folder_apps.forget_fields();
    }

    /// What renames and deletes tags in the files of this window.
    pub(crate) fn set_tag_host(&mut self, host: Rc<dyn tags::TagHost>) {
        self.tag_host = Some(host);
    }

    /// What opens the saved search dialog of this window.
    pub(crate) fn set_saved_search_host(&mut self, host: Rc<dyn saved_searches::SavedSearchHost>) {
        self.saved_search_host = Some(host);
    }

    /// What opens the rsync pair dialogs of this window.
    pub(crate) fn set_sync_host(&mut self, host: Rc<dyn cloud_rsync::SyncHost>) {
        self.sync_host = Some(host);
    }

    fn apply(&mut self, msg: Msg, cx: &mut Context<Self>) {
        match msg {
            Msg::Autostart(result) => self.autostart.answer(result),
            Msg::DefaultFm(result) => self.default_fm.answer(result),
            Msg::Backup(done) => {
                if self.backup.done(done, cx) {
                    self.forget_edits();
                }
            }
            Msg::Favorites(done) => self.favorites.done(done, cx),
            Msg::FolderPrograms(found) => self.folder_apps.found(found),
        }
        cx.notify();
    }

    /// Scrolls the shown page to its section headed by message id `section` at the next drawing.
    pub(crate) fn scroll_to_section(&mut self, section: &'static str) {
        self.anchor = Some(section);
    }

    /// Shows `page` (the window is already open).
    pub(crate) fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.anchor = None;
        self.search.update(cx, |s, cx| s.set_text("", cx));
        self.scroll.set_offset(gpui::Point::default());
        if page == Page::Shortcuts {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// True while a shortcut is being recorded: keys and clicks belong to the recorder then, not to the window.
    pub(crate) fn captures_keys(&self) -> bool {
        self.shortcuts.recording()
    }
}
