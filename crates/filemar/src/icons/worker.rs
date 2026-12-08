//! Worker threads that ask the platform for icons, thumbnails and type names. Requests wait in a stack: the newest
//! (what just scrolled into view) is served first. Requests of a folder that was left are skipped.
//!
//! Thumbnails have their own queue and threads: a system thumbnailer may take seconds (a long video, a network
//! drive) and must never hold up the icons. A request that panics (a broken file in a decoder) is answered with
//! "no image" and the thread goes on, so thumbnails never stop part-way through a folder.
//!
//! Images are converted to GPUI's [`RenderImage`] (BGRA) here, so the UI thread only stores the result.

use super::key::CacheKey;
use filemar_core::folder_colors::Rgb;
use filemar_fs::listing::FileType;
use filemar_fs::path::LocalPath;
use filemar_platform::{Image, PlaceIcon};
use filemar_ui_base::color::{self, RgbaExt as _};
use filemar_view::icon::{Icon, IconGeneration};
use gpui::RenderImage;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};

/// Threads serving icons and type names.
pub(super) const ICON_WORKERS: usize = 2;
/// Threads serving thumbnails.
pub(super) const THUMB_WORKERS: usize = 3;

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
    Image(Option<Icon>),
    Name(Option<String>),
    /// The folder was left before the request was served.
    Skipped,
}

pub(super) struct Done {
    pub(crate) key: CacheKey,
    pub(crate) scope: Scope,
    pub(crate) out: Output,
}

#[derive(Default)]
pub(super) struct Queue {
    stack: Mutex<Vec<Request>>,
    ready: Condvar,
}

impl Queue {
    pub(super) fn push(&self, request: Request) {
        self.stack.lock().expect("icon queue").push(request);
        self.ready.notify_one();
    }

    /// Drops all waiting requests of folder generation `generation` (the folder was left).
    pub(super) fn drop_generation(&self, generation: IconGeneration) {
        self.stack.lock().expect("icon queue").retain(|r| r.scope != Scope::Folder(generation));
    }

    fn pop(&self) -> Request {
        let mut stack = self.stack.lock().expect("icon queue");
        loop {
            if let Some(r) = stack.pop() {
                return r;
            }
            stack = self.ready.wait(stack).expect("icon queue");
        }
    }
}

/// Starts `count` threads named `name-<n>` serving `queue`.
pub(super) fn spawn(name: &str, count: usize, queue: Arc<Queue>, live: Live, tx: Sender<Done>, wake: Wake) {
    for n in 0..count {
        let (queue, live, tx, wake) = (queue.clone(), live.clone(), tx.clone(), wake.clone());
        let spawned = filemar_ui_base::worker::service(format!("{name}-{n}"), move || {
            loop {
                let request = queue.pop();
                let stale = match request.scope {
                    Scope::Session => false,
                    Scope::Folder(g) => !live.lock().unwrap_or_else(|e| e.into_inner()).contains(&g),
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

/// The platform's RGBA image as a GPUI image (BGRA, as the sprite atlas wants it).
pub(super) fn render_image(mut image: Image) -> Option<Icon> {
    let (w, h) = (image.width, image.height);
    if w == 0 || h == 0 || image.rgba.len() != (w as usize) * (h as usize) * 4 {
        return None;
    }
    for p in image.rgba.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(w, h, image.rgba)?;
    let frame = image::Frame::new(buffer);
    Some(Icon { image: Arc::new(RenderImage::new(smallvec::smallvec![frame])), width: w, height: h })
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
