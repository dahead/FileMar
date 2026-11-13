//! The settings window (Tools → Settings, Ctrl+,): pages on the left, a search box across all pages, changes take
//! effect at once (no OK/Cancel – every setting shows its state and can be switched back). F1 opens it on the
//! keyboard shortcuts page, Help → About on the about page. A modal dialog of the window; changes
//! go through the [`Shared`] global, so every window (theme, language, keymap) follows at once.

mod about;
mod autostart;
mod backup;
mod custom;
mod dates;
mod files;
pub mod groups;
mod pages;
mod places;
pub use places::ops as place_ops;
mod plugin_details;
mod plugin_settings;
mod plugins;
pub(crate) mod rows;
mod sections;
pub mod shortcuts;
mod theme_card;
pub mod updates;
mod view;

use crate::shared::Shared;
use crate::widgets::dropdown::DropdownSlot;
use crate::widgets::{InputEvent, TextInput};
use filemar_core::i18n::t;
use filemar_core::tr_mark;
use gpui::{
    App, AppContext as _, BorrowAppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle,
    Subscription, Task, Window,
};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Appearance,
    Files,
    /// The lists of the navigation pane's sections ("Manage …" in their header menu).
    Pinned,
    Favorites,
    Bookmarks,
    Shell,
    Windows,
    Shortcuts,
    Groups,
    Commands,
    Plugins,
    Updates,
    About,
}

impl Page {
    const ALL: [Page; 14] = [
        Page::General,
        Page::Appearance,
        Page::Files,
        Page::Pinned,
        Page::Favorites,
        Page::Bookmarks,
        Page::Groups,
        Page::Commands,
        Page::Plugins,
        Page::Shell,
        Page::Windows,
        Page::Shortcuts,
        Page::Updates,
        Page::About,
    ];

    fn title(self) -> &'static str {
        t(match self {
            Page::General => tr_mark!("General"),
            Page::Appearance => tr_mark!("Appearance"),
            Page::Files => tr_mark!("Files and folders"),
            Page::Pinned => tr_mark!("Pinned"),
            Page::Favorites => tr_mark!("Favorites"),
            Page::Bookmarks => tr_mark!("Bookmarks"),
            Page::Shell => tr_mark!("Shell"),
            Page::Windows => tr_mark!("Windows and tabs"),
            Page::Groups => tr_mark!("Tab groups"),
            Page::Commands => tr_mark!("Custom commands"),
            Page::Plugins => tr_mark!("Plugins"),
            Page::Shortcuts => tr_mark!("Keyboard shortcuts"),
            Page::Updates => tr_mark!("Updates"),
            Page::About => tr_mark!("About filemar"),
        })
    }

    /// The page that manages the list of a navigation pane section (Pinned, Favorites, Bookmarks).
    pub fn managing(section: filemar_core::sidebar::SidebarSection) -> Option<Page> {
        use filemar_core::sidebar::SidebarSection as S;
        match section {
            S::Pinned => Some(Page::Pinned),
            S::Favorites => Some(Page::Favorites),
            S::Bookmarks => Some(Page::Bookmarks),
            S::QuickAccess | S::Cloud | S::Drives | S::Network | S::Plugins => None,
        }
    }

    /// Whether the page exists on this platform (Bookmarks: only where the system has a bookmarks file).
    fn available(self, caps: filemar_platform::Capabilities) -> bool {
        self != Page::Bookmarks || caps.bookmarks
    }
}

pub enum SettingsEvent {
    Close,
}

/// Results of the settings window's workers.
pub enum Msg {
    Autostart(Result<bool, String>),
    DefaultFm(Result<bool, String>),
    Backup(backup::Done),
    Pinned(Vec<std::path::PathBuf>),
    Places(places::transfer::Done),
    PluginStaged(Result<Box<crate::plugins::package::Staged>, String>),
}

pub struct SettingsDialog {
    page: Page,
    search: Entity<TextInput>,
    focus: FocusHandle,
    /// The page list's one Tab stop, on the shown page's entry (Up / Down choose the page).
    nav_focus: FocusHandle,
    menus: DropdownSlot,
    scroll: ScrollHandle,
    shortcuts: shortcuts::Editor,
    groups: groups::GroupsPage,
    custom: custom::CustomPage,
    backup: backup::Backup,
    places: places::PlacesPage,
    plugins: plugins::PluginsPage,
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

impl SettingsDialog {
    /// The shortcut editor of the "Keyboard shortcuts" page (self-test).
    pub fn bench_shortcuts(&mut self) -> &mut shortcuts::Editor {
        &mut self.shortcuts
    }

    /// Why the shortcut editor refused the last keys (self-test).
    pub fn bench_refused(&self) -> Option<String> {
        self.shortcuts.bench_refused()
    }

    /// How far the page is scrolled (self-test): 0 at the top.
    pub fn bench_scroll_offset(&self) -> f32 {
        -f32::from(self.scroll.offset().y)
    }
}

impl SettingsDialog {
    /// The settings on `page`. `group_host` gives the tab groups of all windows, `update_host` the update state.
    pub fn new(
        page: Page,
        renderer: String,
        group_host: Rc<dyn groups::GroupHost>,
        update_host: Rc<dyn updates::UpdateHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, task) = crate::dialogs::pump(cx, Self::apply);
        let search = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t("Find in settings")));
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
        // The result of the last plugin change belongs to the visit of the page it was made on.
        cx.update_global::<Shared, _>(|s, _| s.plugins.message = None);
        // Settings changed elsewhere (menus, another window, an import) show at once.
        let observe = cx.observe_global::<Shared>(|_, cx| cx.notify());
        // Plugin logs do not change the shared state (`plugins/journal.rs`).
        let logs = cx.observe_global::<crate::plugins::LogsChanged>(|_, cx| cx.notify());
        // What was typed last is not lost when the window closes before the pause.
        let release = cx.on_release(|d, cx| d.flush_typed(cx));
        let platform = Shared::get(cx).platform;
        refresh_page(page, cx);
        SettingsDialog {
            page,
            search,
            focus: cx.focus_handle(),
            nav_focus: cx.focus_handle().tab_stop(true),
            menus: DropdownSlot::default(),
            scroll: ScrollHandle::new(),
            shortcuts: Default::default(),
            groups: Default::default(),
            custom: Default::default(),
            backup: Default::default(),
            places: Default::default(),
            plugins: Default::default(),
            date_pattern: None,
            autostart: autostart::OsSwitch::autostart(platform, tx.clone()),
            default_fm: autostart::OsSwitch::default_file_manager(platform, tx.clone()),
            sliders: None,
            update_url: None,
            renderer,
            group_host,
            update_host,
            tx,
            typed: Vec::new(),
            typed_flush: None,
            _pump: task,
            _subs: vec![sub, observe, logs, release],
        }
    }

    fn apply(&mut self, msg: Msg, cx: &mut Context<Self>) {
        match msg {
            Msg::Autostart(result) => self.autostart.answer(result),
            Msg::DefaultFm(result) => self.default_fm.answer(result),
            Msg::Backup(done) => self.backup.done(done, cx),
            Msg::Pinned(found) => self.places.found(found, cx),
            Msg::Places(done) => self.places.done(done, cx),
            Msg::PluginStaged(staged) => self.plugins.staged(staged),
        }
        cx.notify();
    }

    /// Shows `page` (the window is already open).
    pub fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        refresh_page(page, cx);
        self.search.update(cx, |s, cx| s.set_text("", cx));
        self.scroll.set_offset(gpui::Point::default());
        if page == Page::Shortcuts {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// True while a shortcut is being recorded: keys and clicks belong to the recorder then, not to the window.
    pub fn captures_keys(&self) -> bool {
        self.shortcuts.recording()
    }
}

/// Lists another program may have changed are read again when their page opens (the GTK bookmarks).
fn refresh_page(page: Page, cx: &App) {
    if page == Page::Bookmarks {
        Shared::get(cx).bookmarks.refresh();
    }
}
