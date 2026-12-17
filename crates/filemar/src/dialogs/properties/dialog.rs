//! The properties dialog's entity: the items, the shown page, the workers' channel and the page's actions (pager,
//! hash, permissions).

use super::hash::Hash;
use super::items::{Items, PropertiesOf};
use super::mode::ModeError;
use super::msg::{Msg, PageMsg};
use super::page::Page;
use super::read::{read_all, read_page, remote_fs};
use super::rows::PropertyField;
use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::base::{DialogEvent, pump};
use crate::widgets::dropdown::DropdownSlot;
use crate::widgets::modal;
use crate::widgets::selectable::Selectable;
use crate::widgets::{InputEvent, TextInput};
use filemar_fs::control::Control;
use filemar_fs::listing::{Right, UnixMode, Who};
use filemar_fs::path::ItemLocation;
use filemar_fs::usage::HashAlgorithm;
use futures::channel::mpsc::UnboundedSender;
use gpui::ScrollHandle;
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Task, Window};
use std::time::{Duration, Instant};

pub(crate) struct Properties {
    items: Items,
    /// The shown item; `None` is the summary of several items.
    page: Option<Page>,
    generation: u64,
    control: Control,
    tx: UnboundedSender<Msg>,
    _pump: Task<()>,
    focus: FocusHandle,
    /// Selection of the values (they can be selected and copied); new for every page.
    selection: Entity<Selectable<PropertyField>>,
    /// Algorithm of the hash, chosen next to it (remembered in the settings).
    hash_algorithm: HashAlgorithm,
    /// The open drop-down.
    menus: DropdownSlot<PropertiesMenu>,
    /// The scroll area of the access list.
    access_scroll: ScrollHandle,
}

/// The drop-downs of the properties dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PropertiesMenu {
    HashAlgorithm,
}

impl From<PropertiesMenu> for gpui::ElementId {
    fn from(menu: PropertiesMenu) -> Self {
        match menu {
            PropertiesMenu::HashAlgorithm => "hash-algorithm".into(),
        }
    }
}

impl EventEmitter<DialogEvent> for Properties {}

impl Focusable for Properties {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for Properties {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl Properties {
    /// Properties of `of` (at least one item; [`PropertiesOf::is_empty`] tells).
    pub(crate) fn new(of: PropertiesOf, hash_algorithm: HashAlgorithm, cx: &mut Context<Self>) -> Self {
        let (tx, task) = pump(cx, Self::apply);
        let control = Control::new();
        let items = Items::new(of);
        let (worker_tx, worker_items, worker_control) = (tx.clone(), items.all().to_vec(), control.clone());
        let subject = items.subject();
        filemar_ui_base::worker::spawn("properties", move || {
            read_all(worker_items, subject, worker_control, worker_tx)
        });
        let single = items.len() == 1;
        let mut this = Properties {
            items,
            page: None,
            generation: 0,
            control,
            tx,
            _pump: task,
            focus: cx.focus_handle(),
            selection: cx.new(Selectable::new),
            hash_algorithm,
            menus: Default::default(),
            access_scroll: ScrollHandle::new(),
        };
        if single {
            this.show(Some(0), cx);
        }
        this
    }

    fn apply(&mut self, msg: Msg, cx: &mut Context<Self>) {
        match msg {
            Msg::Meta(metas) => self.items.set_metas(metas),
            Msg::Total(size, done) => self.items.set_total(size, done),
            Msg::TotalSpace(space) => self.items.set_total_space(space),
            Msg::Page(generation, PageMsg::Mode(result)) if generation == self.generation => self.mode_answered(result),
            Msg::Page(generation, msg) => {
                let Some(page) = self.page.as_mut().filter(|_| generation == self.generation) else { return };
                if !page.apply(msg) {
                    return;
                }
            }
        }
        cx.notify();
    }

    pub(super) fn items(&self) -> &Items {
        &self.items
    }

    pub(super) fn page(&self) -> Option<&Page> {
        self.page.as_ref()
    }

    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    pub(super) fn selection(&self) -> &Entity<Selectable<PropertyField>> {
        &self.selection
    }

    pub(super) fn access_scroll(&self) -> &ScrollHandle {
        &self.access_scroll
    }

    pub(super) fn hash_algorithm(&self) -> HashAlgorithm {
        self.hash_algorithm
    }

    pub(super) fn menus(&self) -> &DropdownSlot<PropertiesMenu> {
        &self.menus
    }

    /// The drop-down's slot, for the drop-down widget.
    pub(super) fn menus_mut(&mut self) -> &mut DropdownSlot<PropertiesMenu> {
        &mut self.menus
    }

    /// Shows item `index` (`None`: the summary) and starts reading what its page shows.
    pub(super) fn show(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.generation += 1;
        self.selection = cx.new(Selectable::new);
        self.page = index.map(|index| {
            let control = Control::new();
            let (tx, item, worker_control) = (self.tx.clone(), self.items.item(index).clone(), control.clone());
            let (generation, subject) = (self.generation, self.items.subject());
            filemar_ui_base::worker::spawn("properties-item", move || {
                read_page(&item, subject, generation, &worker_control, &tx)
            });
            Page::new(index, control)
        });
        cx.notify();
    }

    /// Previous (`-1`) or next (`1`) page; the summary comes before the first item.
    pub(super) fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if !self.items.paged() {
            return;
        }
        // Positions: 0 = summary, 1.. = items.
        let at = self.page.as_ref().map_or(0, |p| p.index() + 1) as isize;
        let to = (at + delta).clamp(0, self.items.len() as isize);
        if to != at {
            self.show((to > 0).then(|| to as usize - 1), cx);
        }
    }

    /// True when the shown page is a file on this computer (the hash section is shown).
    pub(super) fn page_is_file(&self) -> bool {
        let Some(page) = &self.page else { return false };
        self.items.item(page.index()).local().is_some()
            && self.items.meta(page.index()).is_some_and(|m| !m.kind.is_folder())
    }

    pub(super) fn start_hash(&mut self, cx: &mut Context<Self>) {
        let Some(page) = &mut self.page else { return };
        let Some(path) = self.items.item(page.index()).local().cloned() else { return };
        let (run, control) = page.start_hash();
        let (tx, algorithm, generation) = (self.tx.clone(), self.hash_algorithm, self.generation);
        filemar_ui_base::worker::spawn("file-hash", move || {
            let mut last = Instant::now();
            let send = |msg| {
                let _ = tx.unbounded_send(Msg::Page(generation, msg));
            };
            let result = filemar_fs::usage::file_hash(&path, algorithm, &control, &mut |read| {
                if last.elapsed() >= Duration::from_millis(100) {
                    last = Instant::now();
                    send(PageMsg::HashProgress { run, read });
                }
            });
            send(PageMsg::Hash { run, result });
        });
        cx.notify();
    }

    /// Chooses the hash algorithm and remembers it; a hash that runs or is shown is calculated again with it.
    pub(super) fn set_hash_algorithm(&mut self, algorithm: HashAlgorithm, cx: &mut Context<Self>) {
        if algorithm == self.hash_algorithm {
            return;
        }
        self.hash_algorithm = algorithm;
        SettingsStore::update(cx, |s| s.tools.hash_algorithm = algorithm);
        let Some(page) = &mut self.page else { return };
        if !matches!(page.hash(), Hash::Idle) {
            page.clear_compare();
            self.start_hash(cx);
        }
        cx.notify();
    }

    pub(super) fn cancel_hash(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = &self.page {
            page.cancel_hash();
        }
        cx.notify();
    }

    /// The compare field below a finished hash (created when first shown).
    pub(super) fn compare_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<TextInput>> {
        let page = self.page.as_mut()?;
        if let Some(field) = page.compare() {
            return Some(field.clone());
        }
        let placeholder = filemar_i18n::t("props.paste_hash_compare");
        let field = cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(placeholder));
        let sub = cx.subscribe(&field, |_, _, e: &InputEvent, cx| match e {
            InputEvent::Cancel | InputEvent::Submit => cx.emit(DialogEvent::Close),
            _ => cx.notify(),
        });
        page.set_compare(field.clone(), sub);
        Some(field)
    }

    /// Flips `right` of `who` in the shown item's permission bits.
    pub(super) fn toggle_mode(&mut self, who: Who, right: Right, cx: &mut Context<Self>) {
        let Some(page) = &mut self.page else { return };
        if !page.has_mode() {
            return;
        }
        if let Some(send) = page.toggle_mode(who, right) {
            self.send_mode(send);
        }
        cx.notify();
    }

    /// The item answered the running change (`Ok`: the bits it has now).
    fn mode_answered(&mut self, result: Result<UnixMode, ModeError>) {
        let Some(page) = &mut self.page else { return };
        if let Some(next) = page.mode_answered(result) {
            self.send_mode(next);
        }
    }

    /// Sets the shown item's bits to `mode` on a worker; the answer comes as [`PageMsg::Mode`].
    fn send_mode(&self, mode: UnixMode) {
        let Some(page) = &self.page else { return };
        let (platform, tx, item, generation) =
            (filemar_platform::current(), self.tx.clone(), self.items.item(page.index()).clone(), self.generation);
        filemar_ui_base::worker::spawn("chmod", move || {
            let result = match &item {
                ItemLocation::Remote(remote) => {
                    remote_fs(remote).and_then(|fs| fs.set_mode(&remote.path, mode)).map_err(ModeError::Failed)
                }
                ItemLocation::Local(local) => platform.items().set_permissions(local, mode).map_err(ModeError::Failed),
                ItemLocation::InArchive(_) => Err(ModeError::InArchive),
            };
            let result = result.map(|()| mode);
            let _ = tx.unbounded_send(Msg::Page(generation, PageMsg::Mode(result)));
        });
    }
}
