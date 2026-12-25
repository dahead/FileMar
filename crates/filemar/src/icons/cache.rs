//! The process's icon cache as a GPUI global: lookups by what is shown (type, item, thumbnail, folder color, place,
//! program, type name), each answered from the images ([`Images`]) or asked of the worker pool ([`Pool`]), and the
//! lists and windows to notify when results arrive.

use super::ahead::{AheadFile, AheadRuns, ShownFiles};
use super::bars::BarReveal;
use super::images::{Found, Icon, Images, OtherSize};
use super::key::{CacheKey, KeyKind, SizedImage};
use super::pool::Pool;
use super::worker::{self, AheadProgress, Job, Output, Request, Scope};
use filemar_core::folder_colors::Rgb;
use filemar_fs::listing::FileType;
use filemar_platform::PlaceIcon;
use filemar_ui_base::anim;
use filemar_view::icon::{Arrival, Asked, IconGeneration, ItemAt, LocalItem, ThumbStamp, Thumbnail};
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
    /// How the icons of each window's bars come into view, by the window's root.
    pub(super) bars: HashMap<EntityId, BarReveal>,
    /// The root of the window drawn last.
    pub(super) drawn: Option<EntityId>,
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
            bars: HashMap::new(),
            drawn: None,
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
    /// behind the ones in view – at the sizes the view asked thumbnails at; `shown` and `files` give the files, in
    /// the order the view shows them (`files` is called only when there is something to make): at a new size all of
    /// them are made, else those that came or changed since. With `on` off, and at a size the view no longer shows,
    /// what still waits is dropped.
    pub(crate) fn thumbnails_ahead(
        &mut self,
        generation: IconGeneration,
        on: bool,
        shown: ShownFiles,
        files: impl FnOnce() -> Vec<AheadFile>,
    ) {
        let step = self.ahead.step(generation, on, shown, files);
        for px in step.stop {
            self.pool.drop_ahead(generation, Some(px));
        }
        for batch in step.make {
            self.pool.make_ahead(generation, batch.px, batch.files);
        }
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

    /// What `find` looks up, and whether it was not ready; what the caller missed before stays noted.
    pub(super) fn look_up(&mut self, find: impl FnOnce(&mut Icons) -> Option<Icon>) -> (Option<Icon>, bool) {
        let before = self.take_missed();
        let icon = find(self);
        (icon, std::mem::replace(&mut self.missed, before))
    }

    /// Window `window` is gone.
    pub(crate) fn window_closed(&mut self, window: EntityId) {
        self.bars.remove(&window);
        self.waiting_windows.retain(|&waiting| waiting != window);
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
        let key = CacheKey::new(KeyKind::Type, |h| ty.hash(h));
        self.lookup(SizedImage::new(key, px), Scope::Session, || Job::Type { ty: ty.clone(), px })
    }

    pub(crate) fn item_icon(&mut self, item: LocalItem, px: u32, generation: IconGeneration) -> Option<Icon> {
        let key = CacheKey::new(KeyKind::Item, |h| item.at().hash(h));
        self.lookup(SizedImage::new(key, px), Scope::Folder(generation), || Job::Item { path: item.path(), px })
    }

    /// The icon of a custom command's program (valid everywhere, like type icons).
    pub(crate) fn program_icon(&mut self, program: &str, px: u32) -> Option<Icon> {
        let key = CacheKey::new(KeyKind::Program, |h| program.hash(h));
        self.lookup(SizedImage::new(key, px), Scope::Session, || Job::Program { program: program.to_owned(), px })
    }

    /// The thumbnail of a file as it is now: `stamp` is its modification time and size, so a file that was
    /// overwritten gets a new picture (the old one ages out of the cache).
    pub(crate) fn thumbnail(
        &mut self,
        item: LocalItem,
        stamp: ThumbStamp,
        px: u32,
        generation: IconGeneration,
    ) -> Thumbnail {
        self.ahead.asked(generation, px);
        let key = CacheKey::new(KeyKind::Thumb, |h| (item.at(), stamp).hash(h));
        let of = SizedImage::new(key, px);
        match self.find(of, Scope::Folder(generation), || Job::Thumb { path: item.path(), px }) {
            Found::Ready(icon) => Thumbnail::Here(icon),
            Found::Missing(answered) => Thumbnail::Refused(answered),
            Found::Waiting(asked, known) | Found::Asked(asked, known) => match known {
                OtherSize::Shown(icon) => Thumbnail::Here(icon),
                OtherSize::Refused(answered) => Thumbnail::Refused(answered),
                OtherSize::Unknown => Thumbnail::Coming(asked),
            },
        }
    }

    /// The view of `generation` shows files' thumbnails at `px`, though it asked for none there (only folders in
    /// view): thumbnails made ahead start at that size as if one had been asked for.
    pub(crate) fn shows_thumbnails_at(&mut self, px: u32, generation: IconGeneration) {
        self.ahead.asked(generation, px);
    }

    /// The folder icon painted in `color` (folder colors).
    pub(crate) fn folder_icon(&mut self, color: Rgb, px: u32) -> Option<Icon> {
        let key = CacheKey::new(KeyKind::Folder, |h| color.hash(h));
        self.lookup(SizedImage::new(key, px), Scope::Session, || Job::Folder { color, px })
    }

    /// The icon of a place (drive, user folder, This PC, …); valid for the whole session like type icons. `path`
    /// only counts where the platform's icon depends on it ([`PlaceIcon::per_path`]).
    pub(crate) fn place_icon(&mut self, place: PlaceIcon, at: ItemAt, px: u32) -> Option<Icon> {
        let at = place.per_path().then_some(at);
        let key = CacheKey::new(KeyKind::Place, |h| (place, at).hash(h));
        // The platform reads the path only where the icon depends on it.
        self.lookup(SizedImage::new(key, px), Scope::Session, || Job::Place {
            place,
            path: at.map(|at| at.path()).unwrap_or_default(),
            px,
        })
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
                CacheKey::new(KeyKind::Place, |h| (place, at).hash(h))
            }
            (None, Some(color)) => CacheKey::new(KeyKind::Folder, |h| color.hash(h)),
            (None, None) => CacheKey::new(KeyKind::Type, |h| FileType::Folder.hash(h)),
        };
        self.images.ready(SizedImage::new(key, px))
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

    /// The image `of`; until it is there, the same at another size, if there is one.
    fn lookup(&mut self, of: SizedImage, scope: Scope, job: impl FnOnce() -> Job) -> Option<Icon> {
        match self.find(of, scope, job) {
            Found::Ready(icon) => Some(icon),
            Found::Waiting(_, known) | Found::Asked(_, known) => known.into_icon(),
            Found::Missing(_) => None,
        }
    }

    /// Finds the image `of`, asked of the workers with `job` when it is not known.
    fn find(&mut self, of: SizedImage, scope: Scope, job: impl FnOnce() -> Job) -> Found {
        let found = self.images.lookup(of, scope, Asked::at(anim::now()));
        match &found {
            Found::Ready(_) | Found::Missing(_) => {}
            Found::Waiting(..) => self.missed = true,
            Found::Asked(..) => {
                self.missed = true;
                self.pool.push(Request { key: of.key(), job: job(), scope });
            }
        }
        found
    }
}
