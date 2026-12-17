//! The settings window as a dialog entity: the shown page, the search box, the page list's focus, the open drop-down,
//! the pages' state ([`Parts`]), the window's hosts, the workers' channel and the typed changes waiting for a pause.

use super::hosts::{GroupHost, Hosts, SavedSearchHost, SyncHost, TagHost, UpdateHost};
use super::msg::{Msg, Pump};
use super::page::{Page, SettingsAt, SettingsSection};
use super::parts::Parts;
use super::parts::os_switch::OsSwitches;
use super::setting_id::SettingsMenu;
use super::typed::{TYPING_PAUSE, TypedEdits};
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::modal;

use crate::widgets::dropdown::{DropdownSlot, OpenMenu};
use crate::widgets::{InputEvent, TextInput};
use filemar_core::settings::Settings;
use filemar_i18n::t;
use futures::channel::mpsc::UnboundedSender;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle, Subscription, Window,
};
use std::rc::Rc;

pub(crate) enum SettingsEvent {
    Close,
}

pub(crate) struct SettingsDialog {
    page: Page,
    /// A section of the page to scroll to at the next drawing.
    anchor: Option<SettingsSection>,
    search: Entity<TextInput>,
    focus: FocusHandle,
    /// The page list's one Tab stop, on the shown page's entry (Up / Down choose the page).
    nav_focus: FocusHandle,
    menus: DropdownSlot<SettingsMenu>,
    scroll: ScrollHandle,
    parts: Parts,
    hosts: Hosts,
    pump: Pump,
    /// Changes typed into fields, applied after a pause ([`Self::change_typed`]).
    typed: TypedEdits,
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
    /// The settings opened `at` a page or section. `group_host` gives the tab groups of all windows, `update_host` the
    /// update state.
    pub(crate) fn new(
        at: SettingsAt,
        renderer: String,
        group_host: Rc<dyn GroupHost>,
        update_host: Rc<dyn UpdateHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, task) = crate::dialogs::pump(cx, Self::apply);
        let search =
            cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(t("prefs.find_settings")));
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
        let observe = cx.observe_global::<SettingsStore>(|_, cx| cx.notify());
        // What was typed last is not lost when the window closes before the pause.
        let release = cx.on_release(|d, cx| d.flush_typed(cx));
        let parts = Parts {
            shortcuts: Default::default(),
            groups: Default::default(),
            custom: Default::default(),
            folder_apps: Default::default(),
            custom_shells: Default::default(),
            backup: Default::default(),
            clear_data: Default::default(),
            favorites: Default::default(),
            saved_searches: Default::default(),
            tags: Default::default(),
            os: OsSwitches::new(&tx),
            fields: Default::default(),
            renderer,
        };
        SettingsDialog {
            page: at.page(),
            anchor: at.section(),
            search,
            focus: cx.focus_handle(),
            nav_focus: cx.focus_handle().tab_stop(true),
            menus: DropdownSlot::default(),
            scroll: ScrollHandle::new(),
            parts,
            hosts: Hosts { group: group_host, update: update_host, tag: None, saved_search: None, sync: None },
            pump: Pump::new(tx, task),
            typed: TypedEdits::default(),
            _subs: vec![sub, observe, release],
        }
    }

    /// Imported settings replaced the current ones: typed changes still waiting would overwrite them, and fields made
    /// from the old values would show those; both go (the fields are made again from the imported values).
    fn forget_edits(&mut self) {
        self.typed.clear();
        self.parts.fields = Default::default();
        self.parts.custom.forget();
        self.parts.custom_shells.forget();
        self.parts.folder_apps.editor_mut().forget();
        self.parts.saved_searches.forget();
    }

    /// What renames and deletes tags in the files of this window.
    pub(crate) fn set_tag_host(&mut self, host: Rc<dyn TagHost>) {
        self.hosts.tag = Some(host);
    }

    /// What opens the saved search dialog of this window.
    pub(crate) fn set_saved_search_host(&mut self, host: Rc<dyn SavedSearchHost>) {
        self.hosts.saved_search = Some(host);
    }

    /// What opens the rsync pair dialogs of this window.
    pub(crate) fn set_sync_host(&mut self, host: Rc<dyn SyncHost>) {
        self.hosts.sync = Some(host);
    }

    fn apply(&mut self, msg: Msg, cx: &mut Context<Self>) {
        match msg {
            Msg::Os(setting, result) => self.parts.os.answer(setting, result),
            Msg::Backup(done) => {
                if self.parts.backup.done(done, cx) {
                    self.forget_edits();
                }
            }
            Msg::Favorites(done) => self.parts.favorites.done(done, cx),
            Msg::Cleared(failures) => self.parts.clear_data.done(failures),
            Msg::FolderPrograms(found) => self.parts.folder_apps.found(found),
        }
        cx.notify();
    }

    /// The section to scroll to at the next drawing.
    pub(crate) fn anchor(&self) -> Option<SettingsSection> {
        self.anchor
    }

    /// The section's heading is item `ix` of the page column: scrolled there, the anchor is done.
    pub(crate) fn anchor_reached(&mut self, ix: usize) {
        self.scroll.scroll_to_top_of_item(ix);
        self.anchor = None;
    }

    /// Shows the page `at` is on, scrolled to its section (the window is already open).
    pub(crate) fn show(&mut self, at: SettingsAt, window: &mut Window, cx: &mut Context<Self>) {
        self.show_page(at.page(), window, cx);
        self.anchor = at.section();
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
        self.parts.shortcuts.recording()
    }

    /// A change typed into a settings field: applied with [`SettingsStore::update`] once typing pauses (or the settings
    /// window closes), not for every keystroke – each application saves and redraws every window.
    pub(crate) fn change_typed(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Settings) + 'static) {
        let flush = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            let _ = this.update(cx, |d, cx| d.flush_typed(cx));
        });
        self.typed.push(Box::new(f), flush);
    }

    /// Applies the typed changes that wait for a pause.
    pub(crate) fn flush_typed(&mut self, cx: &mut App) {
        let changes = self.typed.take();
        if !changes.is_empty() {
            SettingsStore::update(cx, |s| changes.into_iter().for_each(|f| f(s)));
        }
    }

    pub(crate) fn page(&self) -> Page {
        self.page
    }

    /// The search box.
    pub(crate) fn search(&self) -> &Entity<TextInput> {
        &self.search
    }

    /// The window's own focus (the shortcut recorder's keys arrive there).
    pub(crate) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// The page list's Tab stop.
    pub(crate) fn nav_focus(&self) -> &FocusHandle {
        &self.nav_focus
    }

    /// The open drop-down, for drawing.
    pub(crate) fn menus(&self) -> OpenMenu<SettingsMenu> {
        self.menus.view()
    }

    /// The drop-down slot (handed to the drop-downs, which open their menu in it).
    pub(crate) fn menus_mut(&mut self) -> &mut DropdownSlot<SettingsMenu> {
        &mut self.menus
    }

    pub(crate) fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub(crate) fn parts(&self) -> &Parts {
        &self.parts
    }

    pub(crate) fn parts_mut(&mut self) -> &mut Parts {
        &mut self.parts
    }

    pub(crate) fn hosts(&self) -> &Hosts {
        &self.hosts
    }

    /// A sender for a worker of a page.
    pub(crate) fn sender(&self) -> UnboundedSender<Msg> {
        self.pump.sender()
    }
}
