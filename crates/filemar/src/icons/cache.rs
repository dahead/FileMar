//! The process's icon cache as a GPUI global: lookups by what is shown (type, item, thumbnail, folder color, place,
//! program, type name), each answered from the images ([`Images`]) or asked of the worker pool ([`Pool`]), and the
//! lists and windows to notify when results arrive.

use super::images::{Found, Icon, Images};
use super::key::{KIND_FOLDER, KIND_ITEM, KIND_NAME, KIND_PLACE, KIND_THUMB, KIND_TYPE, hash_key};
use super::pool::Pool;
use super::worker::{self, Job, Output, Request};
use filemar_core::folder_colors::Rgb;
use filemar_platform::PlaceIcon;
use filemar_view::icon::{ItemAt, LocalItem};
use futures::StreamExt as _;
use gpui::{App, EntityId, Global, Window};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::Hash;
use std::path::Path;
use std::sync::Arc;

pub(crate) struct Icons {
    pool: Pool,
    images: Images,
    names: HashMap<u64, Option<String>>,
    /// Type names received from the workers so far ([`Icons::names_received`]).
    names_received: u64,
    /// Lists that looked up something not ready yet: notified when results arrive.
    waiting: Vec<EntityId>,
    /// Windows (tab and navigation pane icons) waiting the same way.
    waiting_windows: Vec<EntityId>,
    /// A lookup since [`Icons::take_missed`] found nothing ready.
    missed: bool,
}

impl Global for Icons {}

impl Icons {
    /// The process's cache, started on first use (worker threads and the task that takes their results).
    pub(crate) fn ensure(cx: &mut App) {
        if cx.has_global::<Icons>() {
            return;
        }
        let (wake_tx, mut wake_rx) = futures::channel::mpsc::unbounded::<()>();
        let wake: worker::Wake = Arc::new(move || {
            let _ = wake_tx.unbounded_send(());
        });
        let icons = Icons::new(wake);
        cx.set_global(icons);
        cx.spawn(async move |cx| {
            while wake_rx.next().await.is_some() {
                while wake_rx.try_recv().is_ok() {}
                let (waiting, windows) = cx.update_global::<Icons, _>(|icons, _| {
                    let lists = icons.receive();
                    (lists, std::mem::take(&mut icons.waiting_windows))
                });
                cx.update(|cx| {
                    for view in waiting.into_iter().chain(windows) {
                        cx.notify(view);
                    }
                });
            }
        })
        .detach();
    }

    fn new(wake: worker::Wake) -> Self {
        Self {
            pool: Pool::start(wake),
            images: Images::new(),
            names: HashMap::new(),
            names_received: 0,
            waiting: Vec::new(),
            waiting_windows: Vec::new(),
            missed: false,
        }
    }

    /// Takes finished work from the workers; returns the lists waiting for it.
    fn receive(&mut self) -> Vec<EntityId> {
        self.images.begin_batch();
        while let Some(done) = self.pool.try_recv() {
            match done.out {
                Output::Name(name) => {
                    self.names.insert(done.key, name);
                    self.names_received += 1;
                }
                out => self.images.accept(done.key, done.generation, out),
            }
        }
        self.images.trim();
        std::mem::take(&mut self.waiting)
    }

    /// A list shows another folder: `old` (its previous generation, 0 for none) is dropped with its waiting
    /// requests; returns the generation for the new folder's requests. What is ready stays.
    pub(crate) fn new_folder(&mut self, old: u64) -> u64 {
        let generation = self.pool.new_folder(old);
        if old != 0 {
            // Skipped requests are asked for again when their folder is shown again.
            self.images.drop_pending(old);
        }
        generation
    }

    /// The list owning generation `generation` went away.
    pub(crate) fn release(&mut self, generation: u64) {
        self.pool.release(generation);
        // Requests dropped from the queues would otherwise stay pending for good, and the files never asked for again.
        self.images.drop_pending(generation);
    }

    /// How many type names have arrived so far: when it changes, names [`Self::type_name`] did not have yet may be
    /// there now.
    pub(crate) fn names_received(&self) -> u64 {
        self.names_received
    }

    /// Whether a lookup since the last call found nothing ready (the caller registers with [`Self::wait`]).
    pub(crate) fn take_missed(&mut self) -> bool {
        std::mem::take(&mut self.missed)
    }

    pub(crate) fn wait(&mut self, list: EntityId) {
        if !self.waiting.contains(&list) {
            self.waiting.push(list);
        }
    }

    /// A window drew an icon that is not ready yet: it is drawn again when results arrive.
    pub(crate) fn wait_window(&mut self, window: EntityId) {
        if !self.waiting_windows.contains(&window) {
            self.waiting_windows.push(window);
        }
    }

    /// Frees the sprite atlas space of the images evicted since `window` last did so.
    pub(crate) fn drop_evicted(&mut self, window: &mut Window, cx: &App) {
        self.images.drop_evicted(window, cx);
    }

    pub(crate) fn type_icon(&mut self, ext: &str, dir: bool, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_TYPE, |h| (ext, dir, px).hash(h));
        self.lookup(key, 0, || Job::Type { ext: ext.to_owned(), dir, px })
    }

    pub(crate) fn item_icon(&mut self, item: LocalItem, px: u32, generation: u64) -> Option<Icon> {
        let key = hash_key(KIND_ITEM, |h| (item.at(), px).hash(h));
        self.lookup(key, generation, || Job::Item { path: item.path(), px })
    }

    /// The icon of a custom command's program (valid everywhere, like type icons).
    pub(crate) fn program_icon(&mut self, program: &str, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_TYPE, |h| ("program", program, px).hash(h));
        self.lookup(key, 0, || Job::Program { program: program.to_owned(), px })
    }

    /// The thumbnail of a file as it is now: `stamp` is its modification time and size, so a file that was
    /// overwritten gets a new picture (the old one ages out of the cache).
    pub(crate) fn thumbnail(&mut self, item: LocalItem, stamp: (i64, u64), px: u32, generation: u64) -> Option<Icon> {
        let key = hash_key(KIND_THUMB, |h| (item.at(), stamp, px).hash(h));
        self.lookup(key, generation, || Job::Thumb { path: item.path(), px })
    }

    /// The folder icon painted in `color` (folder colors).
    pub(crate) fn folder_icon(&mut self, color: Rgb, px: u32) -> Option<Icon> {
        let key = hash_key(KIND_FOLDER, |h| (color, px).hash(h));
        self.lookup(key, 0, || Job::Folder { color, px })
    }

    /// The icon of a place (drive, user folder, This PC, …); valid for the whole session like type icons. `path`
    /// only counts where the platform's icon depends on it ([`PlaceIcon::per_path`]).
    pub(crate) fn place_icon(&mut self, place: PlaceIcon, at: ItemAt, px: u32) -> Option<Icon> {
        let at = if place.per_path() { at } else { ItemAt::nowhere() };
        let key = hash_key(KIND_PLACE, |h| (place, at, px).hash(h));
        self.lookup(key, 0, || Job::Place { place, path: at.path(), px })
    }

    /// The icon of a folder shown by its path if it is ready – without asking for it: the icon of `place` (as
    /// [`Icons::place_icon`]), else the folder icon painted in `color`, else the plain one.
    pub(crate) fn ready_path_icon(
        &self,
        place: Option<PlaceIcon>,
        path: &Path,
        color: Option<Rgb>,
        px: u32,
    ) -> Option<Icon> {
        let key = match (place, color) {
            (Some(place), _) => {
                let at = if place.per_path() { ItemAt::of(path) } else { ItemAt::nowhere() };
                hash_key(KIND_PLACE, |h| (place, at, px).hash(h))
            }
            (None, Some(color)) => hash_key(KIND_FOLDER, |h| (color, px).hash(h)),
            (None, None) => hash_key(KIND_TYPE, |h| ("", true, px).hash(h)),
        };
        self.images.ready(key)
    }

    /// Display name of a file type ("Text Document"); `None` while loading or if the system has none.
    pub(crate) fn type_name(&mut self, ext: &str, dir: bool) -> Option<&str> {
        let key = hash_key(KIND_NAME, |h| (ext, dir).hash(h));
        match self.names.entry(key) {
            Entry::Occupied(e) => e.into_mut().as_deref(),
            Entry::Vacant(e) => {
                e.insert(None);
                self.missed = true;
                self.pool.push(Request { key, job: Job::TypeName { ext: ext.to_owned(), dir }, generation: 0 });
                None
            }
        }
    }

    fn lookup(&mut self, key: u64, generation: u64, job: impl FnOnce() -> Job) -> Option<Icon> {
        match self.images.lookup(key, generation) {
            Found::Ready(icon) => Some(icon),
            Found::Waiting => {
                self.missed = true;
                None
            }
            Found::Missing => None,
            Found::Asked => {
                self.missed = true;
                self.pool.push(Request { key, job: job(), generation });
                None
            }
        }
    }
}
