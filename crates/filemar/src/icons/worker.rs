//! Worker threads that ask the platform for icons, thumbnails and type names. Requests wait in a stack: the newest
//! (what just scrolled into view) is served first. Requests of a folder that was left are skipped.
//!
//! Thumbnails have their own queue and threads: a system thumbnailer may take seconds (a long video, a network
//! drive) and must never hold up the icons. A request that panics (a broken file in a decoder) is answered with
//! "no image" and the thread goes on, so thumbnails never stop part-way through a folder.

use filemar_core::folder_colors::Rgb;
use filemar_platform::{Image, Platform};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};

/// Threads serving icons and type names.
pub const ICON_WORKERS: usize = 2;
/// Threads serving thumbnails.
pub const THUMB_WORKERS: usize = 3;

pub enum Job {
    Type { ext: String, dir: bool, px: u32 },
    Item { path: PathBuf, px: u32 },
    Thumb { path: PathBuf, px: u32 },
    Folder { color: Rgb, px: u32 },
    TypeName { ext: String, dir: bool },
}

pub struct Request {
    pub key: u64,
    pub job: Job,
    /// Folder generation the request belongs to; 0 = valid in every folder (type icons, type names).
    pub generation: u64,
}

pub enum Output {
    Image(Option<Image>),
    Name(Option<String>),
    /// The folder was left before the request was served.
    Skipped,
}

pub struct Done {
    pub key: u64,
    pub generation: u64,
    pub out: Output,
}

#[derive(Default)]
pub struct Queue {
    stack: Mutex<Vec<Request>>,
    ready: Condvar,
}

impl Queue {
    pub fn push(&self, request: Request) {
        self.stack.lock().expect("icon queue").push(request);
        self.ready.notify_one();
    }

    /// Drops all waiting requests of other folders than `generation`.
    pub fn retain_generation(&self, generation: u64) {
        self.stack.lock().expect("icon queue").retain(|r| r.generation == 0 || r.generation == generation);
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
pub fn spawn(
    name: &str,
    count: usize,
    platform: &'static dyn Platform,
    queue: Arc<Queue>,
    current: Arc<AtomicU64>,
    tx: Sender<Done>,
    ctx: egui::Context,
) {
    for n in 0..count {
        let (queue, current, tx, ctx) = (queue.clone(), current.clone(), tx.clone(), ctx.clone());
        let spawned = std::thread::Builder::new().name(format!("{name}-{n}")).spawn(move || {
            loop {
                let request = queue.pop();
                let stale = request.generation != 0 && request.generation != current.load(Ordering::Relaxed);
                let out = if stale { Output::Skipped } else { run_guarded(platform, request.job) };
                if tx.send(Done { key: request.key, generation: request.generation, out }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        if let Err(e) = spawned {
            eprintln!("cannot start icon worker: {e}");
        }
    }
}

/// [`run`], turning a panic into "nothing found" so the thread survives it.
fn run_guarded(platform: &dyn Platform, job: Job) -> Output {
    let name = matches!(job, Job::TypeName { .. });
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(platform, job))).unwrap_or(if name {
        Output::Name(None)
    } else {
        Output::Image(None)
    })
}

fn run(platform: &dyn Platform, job: Job) -> Output {
    match job {
        Job::Type { ext, dir, px } => Output::Image(platform.type_icon(&ext, dir, px)),
        Job::Item { path, px } => Output::Image(platform.item_icon(&path, px)),
        Job::Thumb { path, px } => Output::Image(platform.thumbnail(&path, px)),
        Job::Folder { color, px } => Output::Image(platform.type_icon("", true, px).map(|i| recolor(i, color))),
        Job::TypeName { ext, dir } => Output::Name(platform.type_name(&ext, dir)),
    }
}

/// Paints a folder icon in `color`, keeping its shading: each pixel gets the color scaled by its brightness
/// relative to the icon's average brightness.
fn recolor(mut image: Image, color: Rgb) -> Image {
    let luma = |p: &[u8; 4]| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0;
    let (pixels, _) = image.rgba.as_chunks_mut::<4>();
    let (mut sum, mut weight) = (0.0f32, 0.0f32);
    for p in pixels.iter() {
        let a = p[3] as f32 / 255.0;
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
