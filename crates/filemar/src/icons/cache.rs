//! The process's icon cache as a GPUI global: lookups by what is shown (type, item, thumbnail, folder color, place,
//! program, type name), each answered from the images ([`Images`]) or asked of the worker pool ([`Pool`]), and the
//! lists and windows to notify when results arrive.

use super::ahead::AheadRuns;
use super::images::{Found, Icon, Images};
use super::key::{CacheKey, KeyKind};
use super::pool::Pool;
use super::worker::{self, AheadProgress, Job, Output, Request, Scope};
use filemar_core::folder_colors::Rgb;
use filemar_fs::listing::FileType;
use filemar_fs::path::LocalPath;
use filemar_platform::PlaceIcon;
use filemar_ui_base::anim;
use filemar_view::icon::{Arrival, IconGeneration, ItemAt, LocalItem, ThumbStamp};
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
    names: HashMap<CacheKey, Option<String>>,
    /// Type names received from the workers so far ([`Icons::names_received`]).
    names_received: u64,
    /// Lists that looked up something not ready yet: notified when results arrive.
    waiting: Vec<EntityId>,
    /// Windows (tab and navigation pane icons) waiting the same way.
    waiting_windows: Vec<EntityId>,
    /// A lookup since [`Icons::take_missed`] found nothing ready.
    missed: bool,
    /// The shown folders whose thumbnails are made ahead.
    ahead: AheadRuns,
}

impl Global for Icons {}

impl Icons {
    /// Makes the process's cache (worker threads and the task that takes their results); called once by the start.
    pub(crate) fn start(cx: &mut App) {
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
            ahead: AheadRuns::default(),
        }
    }

    /// Takes finished work from the workers; returns the lists waiting for it.
    fn receive(&mut self) -> Vec<EntityId> {
        self.images.begin_batch();
        // One arrival for the batch: its images come into view together.
        let arrived = Arrival::at(anim::now());
        while let Some(done) = self.pool.try_recv() {
            match done.out {
                Output::Name(name) => {
                    self.names.insert(done.key, name);
                    self.names_received += 1;
                }
                out => self.images.accept(done.key, done.scope, out, arrived),
            }
        }
        self.images.trim();
        std::mem::take(&mut self.waiting)
    }

    /// A list shows another folder: `old` (its previous generation, if any) is dropped with its waiting requests;
    /// returns the generation for the new folder's requests. What is ready stays.
    pub(crate) fn new_folder(&mut self, old: Option<IconGeneration>) -> IconGeneration {
        let generation = self.pool.new_folder(old);
        if let Some(old) = old {
            // Skipped requests are asked for again when their folder is shown again.
            self.images.drop_pending(Scope::Folder(old));
            self.ahead.forget(old);
        }
        generation
    }

    /// The list owning generation `generation` went away.
    pub(crate) fn release(&mut self, generation: IconGeneration) {
        self.pool.release(generation);
        // Requests dropped from the queues would otherwise stay pending for good, and the files never asked for again.
        self.images.drop_pending(Scope::Folder(generation));
        self.ahead.forget(generation);
    }

    /// The view of `generation` has painted. `on`: whether the thumbnails of all its files are to be made ahead,
    /// behind the ones in view – at the sizes the view asked thumbnails at; `files` gives the files, in the order
    /// the view shows them, and is called only when there is something to start. With `on` off, and at a size the
    /// view no longer shows, what still waits is dropped.
    pub(crate) fn thumbnails_ahead(
        &mut self,
        generation: IconGeneration,
        on: bool,
        files: impl FnOnce() -> Vec<LocalPath>,
    ) {
        let step = self.ahead.step(generation, on);
        for px in step.stop {
            self.pool.drop_ahead(generation, Some(px));
        }
        let Some((&last, rest)) = step.start.split_last() else { return };
        let files = files();
        for &px in rest {
            self.pool.make_ahead(generation, px, files.iter().cloned());
        }
        self.pool.make_ahead(generation, last, files);
    }

    /// How far the thumbnails of `generation` made ahead are; `None` while none are waiting or being made.
    pub(crate) fn ahead_progress(&self, generation: IconGeneration) -> Option<AheadProgress> {
        self.pool.ahead_progress(generation)
    }

    /// The size in pixels the view of `generation` shows thumbnails at; `None` while it has shown none.
    pub(crate) fn thumbnail_px(&self, generation: IconGeneration) -> Option<u32> {
        self.ahead.shown(generation)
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

    pub(crate) fn type_icon(&mut self, ty: &FileType, px: u32) -> Option<Icon> {
        let key = CacheKey::new(KeyKind::Type, |h| (ty, px).hash(h));
        self.lookup(key, Scope::Session, || Job::Type { ty: ty.clone(), px })
    }

    pub(crate) fn item_icon(&mut self, item: LocalItem, px: u32, generation: IconGeneration) -> Option<Icon> {
        let key = CacheKey::new(KeyKind::Item, |h| (item.at(), px).hash(h));
        self.lookup(key, Scope::Folder(generation), || Job::Item { path: item.path(), px })
    }

    /// The icon of a custom command's program (valid everywhere, like type icons).
    pub(crate) fn program_icon(&mut self, program: &str, px: u32) -> Option<Icon> {
        let key = CacheKey::new(KeyKind::Program, |h| (program, px).hash(h));
        self.lookup(key, Scope::Session, || Job::Program { program: program.to_owned(), px })
    }

    /// The thumbnail of a file as it is now: `stamp` is its modification time and size, so a file that was
    /// overwritten gets a new picture (the old one ages out of the cache).
    pub(crate) fn thumbnail(
        &mut self,
        item: LocalItem,
        stamp: ThumbStamp,
        px: u32,
        generation: IconGeneration,
    ) -> Option<Icon> {
        self.ahead.asked(generation, px);
        let key = CacheKey::new(KeyKind::Thumb, |h| (item.at(), stamp, px).hash(h));
        self.lookup(key, Scope::Folder(generation), || Job::Thumb { path: item.path(), px })
    }

    /// The view of `generation` shows files' thumbnails at `px`, though it asked for none there (only folders in
    /// view): thumbnails made ahead start at that size as if one had been asked for.
    pub(crate) fn shows_thumbnails_at(&mut self, px: u32, generation: IconGeneration) {
        self.ahead.asked(generation, px);
    }

    /// The folder icon painted in `color` (folder colors).
    pub(crate) fn folder_icon(&mut self, color: Rgb, px: u32) -> Option<Icon> {
        let key = CacheKey::new(KeyKind::Folder, |h| (color, px).hash(h));
        self.lookup(key, Scope::Session, || Job::Folder { color, px })
    }

    /// The icon of a place (drive, user folder, This PC, …); valid for the whole session like type icons. `path`
    /// only counts where the platform's icon depends on it ([`PlaceIcon::per_path`]).
    pub(crate) fn place_icon(&mut self, place: PlaceIcon, at: ItemAt, px: u32) -> Option<Icon> {
        let at = place.per_path().then_some(at);
        let key = CacheKey::new(KeyKind::Place, |h| (place, at, px).hash(h));
        // The platform reads the path only where the icon depends on it.
        self.lookup(key, Scope::Session, || Job::Place { place, path: at.map(|at| at.path()).unwrap_or_default(), px })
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
                let at = place.per_path().then(|| ItemAt::of(path));
                CacheKey::new(KeyKind::Place, |h| (place, at, px).hash(h))
            }
            (None, Some(color)) => CacheKey::new(KeyKind::Folder, |h| (color, px).hash(h)),
            (None, None) => CacheKey::new(KeyKind::Type, |h| (&FileType::Folder, px).hash(h)),
        };
        self.images.ready(key)
    }

    /// Display name of a file type ("Text Document"); `None` while loading or if the system has none.
    pub(crate) fn type_name(&mut self, ty: &FileType) -> Option<&str> {
        let key = CacheKey::new(KeyKind::Name, |h| ty.hash(h));
        match self.names.entry(key) {
            Entry::Occupied(e) => e.into_mut().as_deref(),
            Entry::Vacant(e) => {
                e.insert(None);
                self.missed = true;
                self.pool.push(Request { key, job: Job::TypeName { ty: ty.clone() }, scope: Scope::Session });
                None
            }
        }
    }

    fn lookup(&mut self, key: CacheKey, scope: Scope, job: impl FnOnce() -> Job) -> Option<Icon> {
        match self.images.lookup(key, scope) {
            Found::Ready(icon) => Some(icon),
            Found::Waiting => {
                self.missed = true;
                None
            }
            Found::Missing => None,
            Found::Asked => {
                self.missed = true;
                self.pool.push(Request { key, job: job(), scope });
                None
            }
        }
    }
}
