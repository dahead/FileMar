//! Worker threads that ask the platform for icons, thumbnails and type names. Requests wait in a stack: the newest
//! (what just scrolled into view) is served first. Requests of a folder that was left are skipped.
//!
//! Thumbnails have their own queue and threads: a system thumbnailer may take seconds (a long video, a network
//! drive) and must never hold up the icons. A request that panics (a broken file in a decoder) is answered with
//! "no image" and the thread goes on, so thumbnails never stop part-way through a folder.
//!
//! Images are converted to GPUI's [`RenderImage`] (BGRA) here, so the UI thread only stores the result.
//!
//! Thumbnails made ahead ([`Ahead`]) wait behind every request: a thread takes one only while nothing shown is
//! asked for, in the order of the list, and [`THUMB_WORKERS_FOR_SHOWN`] of the thumbnail threads never take one, so
//! a file that scrolls into view never waits for a thumbnailer that is busy with a file nobody sees yet. The queue
//! counts per folder how many were asked for and how many are made ([`AheadProgress`]).

use super::key::CacheKey;
use filemar_core::folder_colors::Rgb;
use filemar_fs::listing::FileType;
use filemar_fs::path::LocalPath;
use filemar_platform::{Image, PlaceIcon};
use filemar_ui_base::color::{self, RgbaExt as _};
use filemar_view::icon::IconGeneration;
use gpui::RenderImage;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};

/// Threads serving icons and type names.
pub(super) const ICON_WORKERS: usize = 2;
/// Threads serving thumbnails.
pub(super) const THUMB_WORKERS: usize = 3;
/// Of those, the threads that serve only what is shown and never make a thumbnail ahead.
pub(super) const THUMB_WORKERS_FOR_SHOWN: usize = 1;

/// Wakes the UI when results are waiting (called from the worker threads).
pub(super) type Wake = Arc<dyn Fn() + Send + Sync>;

/// Folder generations still shown by some list; requests of other generations are skipped.
pub(super) type Live = Arc<Mutex<HashSet<IconGeneration>>>;

/// Where a request's answer is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    /// In every folder, for the whole session (type icons, type names).
    Session,
    /// For the items of one folder a list shows.
    Folder(IconGeneration),
}

pub(super) enum Job {
    Type { ty: FileType, px: u32 },
    Item { path: LocalPath, px: u32 },
    Program { program: String, px: u32 },
    Thumb { path: LocalPath, px: u32 },
    Folder { color: Rgb, px: u32 },
    Place { place: PlaceIcon, path: PathBuf, px: u32 },
    TypeName { ty: FileType },
}

pub(super) struct Request {
    pub(crate) key: CacheKey,
    pub(crate) job: Job,
    pub(crate) scope: Scope,
}

/// A thumbnail to make before its file is shown: it only goes into the system's thumbnail cache, from where it is
/// quick to get once the file scrolls into view. Nothing comes back to the UI.
pub(super) struct Ahead {
    pub(crate) path: LocalPath,
    pub(crate) px: u32,
    /// The shown folder the file belongs to; left folders' thumbnails are not made.
    pub(crate) generation: IconGeneration,
}

/// How far a shown folder's thumbnails made ahead are: of `total` asked for (dropped ones not counted), `done` are
/// made. A run that is finished starts again from zero when more are asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct AheadProgress {
    pub(crate) done: usize,
    pub(crate) total: usize,
}

impl AheadProgress {
    fn finished(&self) -> bool {
        self.done >= self.total
    }
}

/// What a thread takes from a queue.
enum Work {
    /// Something a view shows and waits for.
    Asked(Request),
    Ahead(Ahead),
}

impl Job {
    /// The answer when nothing was found (or the request panicked).
    fn empty_output(&self) -> Output {
        match self {
            Job::TypeName { .. } => Output::Name(None),
            Job::Type { .. }
            | Job::Item { .. }
            | Job::Program { .. }
            | Job::Thumb { .. }
            | Job::Folder { .. }
            | Job::Place { .. } => Output::Image(None),
        }
    }
}

pub(super) enum Output {
    Image(Option<Rendered>),
    Name(Option<String>),
    /// The folder was left before the request was served.
    Skipped,
}

pub(super) struct Done {
    pub(crate) key: CacheKey,
    pub(crate) scope: Scope,
    pub(crate) out: Output,
}

/// What waits in a queue: the requests of what is shown (the newest is served first), and behind them the
/// thumbnails to make ahead (in the order they were asked for) with each folder's progress.
#[derive(Default)]
struct Waiting {
    stack: Vec<Request>,
    ahead: VecDeque<Ahead>,
    runs: HashMap<IconGeneration, AheadProgress>,
}

impl Waiting {
    /// Drops the waiting thumbnails to make ahead that `picked` chooses, taking them off their folders' totals.
    fn drop_ahead_where(&mut self, picked: impl Fn(&Ahead) -> bool) {
        let Waiting { ahead, runs, .. } = self;
        ahead.retain(|a| {
            let gone = picked(a);
            if gone && let Some(run) = runs.get_mut(&a.generation) {
                run.total -= 1;
            }
            !gone
        });
    }
}

#[derive(Default)]
pub(super) struct Queue {
    waiting: Mutex<Waiting>,
    ready: Condvar,
}

impl Queue {
    pub(super) fn push(&self, request: Request) {
        self.waiting.lock().expect("icon queue").stack.push(request);
        // Every thread serves requests, so any one of them will do.
        self.ready.notify_one();
    }

    /// Adds thumbnails to make ahead, behind the ones waiting already.
    pub(super) fn push_ahead(&self, ahead: impl IntoIterator<Item = Ahead>) {
        let mut waiting = self.waiting.lock().expect("icon queue");
        for a in ahead {
            let run = waiting.runs.entry(a.generation).or_default();
            if run.finished() {
                *run = AheadProgress::default();
            }
            run.total += 1;
            waiting.ahead.push_back(a);
        }
        drop(waiting);
        // Not every thread makes thumbnails ahead: one woken alone might be one that does not.
        self.ready.notify_all();
    }

    /// Drops all waiting requests of folder generation `generation` (the folder was left), with its thumbnails to
    /// make ahead.
    pub(super) fn drop_generation(&self, generation: IconGeneration) {
        let mut waiting = self.waiting.lock().expect("icon queue");
        waiting.stack.retain(|r| r.scope != Scope::Folder(generation));
        waiting.ahead.retain(|a| a.generation != generation);
        waiting.runs.remove(&generation);
    }

    /// Drops the thumbnails of `generation` waiting to be made ahead: all of them, or those of `px` only.
    pub(super) fn drop_ahead(&self, generation: IconGeneration, px: Option<u32>) {
        let mut waiting = self.waiting.lock().expect("icon queue");
        waiting.drop_ahead_where(|a| a.generation == generation && px.is_none_or(|px| a.px == px));
    }

    /// A thumbnail of `generation` was made ahead (or skipped, its folder left).
    fn made_ahead(&self, generation: IconGeneration) {
        if let Some(run) = self.waiting.lock().expect("icon queue").runs.get_mut(&generation) {
            run.done += 1;
        }
    }

    /// How far the thumbnails of `generation` made ahead are; `None` while none are waiting or being made.
    pub(super) fn ahead_progress(&self, generation: IconGeneration) -> Option<AheadProgress> {
        let waiting = self.waiting.lock().expect("icon queue");
        waiting.runs.get(&generation).copied().filter(|run| !run.finished())
    }

    /// The next work for a thread; `ahead`: whether it makes thumbnails ahead when nothing shown is asked for.
    fn pop(&self, ahead: bool) -> Work {
        let mut waiting = self.waiting.lock().expect("icon queue");
        loop {
            if let Some(r) = waiting.stack.pop() {
                return Work::Asked(r);
            }
            if let Some(a) = ahead.then(|| waiting.ahead.pop_front()).flatten() {
                return Work::Ahead(a);
            }
            waiting = self.ready.wait(waiting).expect("icon queue");
        }
    }
}

/// Starts `count` threads named `name-<n>` serving `queue`; the first `for_shown` of them never make thumbnails
/// ahead.
pub(super) fn spawn(
    name: &str,
    count: usize,
    for_shown: usize,
    queue: Arc<Queue>,
    live: Live,
    tx: Sender<Done>,
    wake: Wake,
) {
    for n in 0..count {
        let (queue, live, tx, wake) = (queue.clone(), live.clone(), tx.clone(), wake.clone());
        let spawned = filemar_ui_base::worker::service(format!("{name}-{n}"), move || {
            let shown = |g: &IconGeneration| live.lock().unwrap_or_else(|e| e.into_inner()).contains(g);
            loop {
                let request = match queue.pop(n >= for_shown) {
                    Work::Asked(request) => request,
                    Work::Ahead(ahead) => {
                        let generation = ahead.generation;
                        if shown(&generation) {
                            make_ahead(ahead);
                        }
                        queue.made_ahead(generation);
                        continue;
                    }
                };
                let stale = match request.scope {
                    Scope::Session => false,
                    Scope::Folder(g) => !shown(&g),
                };
                let out = if stale { Output::Skipped } else { run_guarded(request.job) };
                if tx.send(Done { key: request.key, scope: request.scope, out }).is_err() {
                    return;
                }
                wake();
            }
        });
        if let Err(e) = spawned {
            filemar_ui_base::trace::log(&format!("cannot start icon worker: {e}"));
        }
    }
}

/// Has the platform make the thumbnail, which puts it into the system's cache; the picture itself is dropped. A
/// panic (a broken file in a decoder) costs this one thumbnail only.
fn make_ahead(ahead: Ahead) {
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        filemar_platform::current().icons().thumbnail(&ahead.path, ahead.px)
    }));
    drop(made);
}

/// [`run`], turning a panic into "nothing found" so the thread survives it.
fn run_guarded(job: Job) -> Output {
    let empty = job.empty_output();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(job))).unwrap_or(empty)
}

fn run(job: Job) -> Output {
    let platform = filemar_platform::current();
    let image = match job {
        Job::Type { ty, px } => platform.icons().type_icon(&ty, px),
        Job::Item { path, px } => platform.icons().item_icon(&path, px),
        Job::Program { program, px } => platform.icons().program_icon(&program, px),
        Job::Thumb { path, px } => platform.icons().thumbnail(&path, px),
        Job::Folder { color, px } => platform.icons().type_icon(&FileType::Folder, px).map(|i| recolor(i, color)),
        Job::Place { place, path, px } => platform.icons().place_icon(place, &path, px),
        Job::TypeName { ty } => return Output::Name(platform.icons().type_name(&ty)),
    };
    Output::Image(image.and_then(render_image))
}

/// An image a worker made, on its way to the cache.
pub(super) struct Rendered {
    pub(super) image: Arc<RenderImage>,
    /// Size in pixels.
    pub(super) width: u32,
    pub(super) height: u32,
}

/// The platform's RGBA image as a GPUI image (BGRA, as the sprite atlas wants it).
pub(super) fn render_image(mut image: Image) -> Option<Rendered> {
    let (w, h) = (image.width, image.height);
    if w == 0 || h == 0 || image.rgba.len() != (w as usize) * (h as usize) * 4 {
        return None;
    }
    for p in image.rgba.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(w, h, image.rgba)?;
    let frame = image::Frame::new(buffer);
    Some(Rendered { image: Arc::new(RenderImage::new(smallvec::smallvec![frame])), width: w, height: h })
}

/// Paints a folder icon in `color`, keeping its shading: each pixel gets the color scaled by its brightness
/// relative to the icon's average brightness.
fn recolor(mut image: Image, color: Rgb) -> Image {
    let luma = |p: &[u8; 4]| color::from_rgba8(*p).luma();
    let (pixels, _) = image.rgba.as_chunks_mut::<4>();
    let (mut sum, mut weight) = (0.0f32, 0.0f32);
    for p in pixels.iter() {
        let a = color::from_rgba8(*p).a;
        sum += luma(p) * a;
        weight += a;
    }
    let average = if weight > 0.0 { (sum / weight).max(0.05) } else { 1.0 };
    for p in pixels.iter_mut() {
        let shade = (luma(p) / average).clamp(0.0, 1.6);
        let channel = |c: u8| (c as f32 * shade).round().clamp(0.0, 255.0) as u8;
        p[0] = channel(color.0);
        p[1] = channel(color.1);
        p[2] = channel(color.2);
    }
    image
}
