//! Worker threads that ask the platform for icons, thumbnails and type names. Requests wait in a stack: the newest
//! (what just scrolled into view) is served first. Requests of a folder that was left are skipped.
//!
//! Thumbnails have their own queue and threads: a system thumbnailer may take seconds (a long video, a network
//! drive) and must never hold up the icons. A request that panics (a broken file in a decoder) is answered with
//! "no image" and the thread goes on, so thumbnails never stop part-way through a folder.
//!
//! Images are converted to GPUI's [`RenderImage`] (BGRA) here, so the UI thread only stores the result.

use filemar_core::folder_colors::Rgb;
use filemar_platform::{Image, Platform};
use gpui::RenderImage;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};

/// Threads serving icons and type names.
pub const ICON_WORKERS: usize = 2;
/// Threads serving thumbnails.
pub const THUMB_WORKERS: usize = 3;

/// Wakes the UI when results are waiting (called from the worker threads).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Folder generations still shown by some list; requests of other generations are skipped.
pub type Live = Arc<Mutex<HashSet<u64>>>;

pub enum Job {
    Type {
        ext: String,
        dir: bool,
        px: u32,
    },
    Item {
        path: PathBuf,
        px: u32,
    },
    Program {
        program: String,
        px: u32,
    },
    Thumb {
        path: PathBuf,
        px: u32,
    },
    /// The thumbnail of a plugin's node with contents (`ext`: of its label): a plugin's, else (`own`) filemar's
    /// from what the node holds.
    NodeThumb {
        path: PathBuf,
        ext: String,
        px: u32,
        own: bool,
    },
    Folder {
        color: Rgb,
        px: u32,
    },
    TypeName {
        ext: String,
        dir: bool,
    },
}

pub struct Request {
    pub key: u64,
    pub job: Job,
    /// Folder generation the request belongs to; 0 = valid in every folder (type icons, type names).
    pub generation: u64,
}

pub enum Output {
    /// The image with its size in pixels.
    Image(Option<(Arc<RenderImage>, u32, u32)>),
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

    /// Drops all waiting requests of folder generation `generation` (the folder was left).
    pub fn drop_generation(&self, generation: u64) {
        self.stack.lock().expect("icon queue").retain(|r| r.generation != generation);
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
    live: Live,
    tx: Sender<Done>,
    wake: Wake,
) {
    for n in 0..count {
        let (queue, live, tx, wake) = (queue.clone(), live.clone(), tx.clone(), wake.clone());
        let spawned = std::thread::Builder::new().name(format!("{name}-{n}")).spawn(move || {
            loop {
                let request = queue.pop();
                let generation = request.generation;
                let left = || generation != 0 && !live.lock().unwrap_or_else(|e| e.into_inner()).contains(&generation);
                let out = if left() { Output::Skipped } else { run_guarded(platform, request.job, &left) };
                if tx.send(Done { key: request.key, generation: request.generation, out }).is_err() {
                    return;
                }
                wake();
            }
        });
        if let Err(e) = spawned {
            eprintln!("cannot start icon worker: {e}");
        }
    }
}

/// [`run`], turning a panic into "nothing found" so the thread survives it.
fn run_guarded(platform: &dyn Platform, job: Job, left: &dyn Fn() -> bool) -> Output {
    let name = matches!(job, Job::TypeName { .. });
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(platform, job, left))).unwrap_or(if name {
        Output::Name(None)
    } else {
        Output::Image(None)
    })
}

/// The plugin asked has a request of the kind open: the image is asked for again when it is drawn next – after
/// a moment, so that a painting list does not spin.
fn busy() -> Output {
    std::thread::sleep(std::time::Duration::from_millis(50));
    Output::Skipped
}

/// filemar's own thumbnail of a node that holds an image: decoded from filemar's copy of the node, which is read
/// for it unless the node is larger than thumbnails are worth.
fn node_thumbnail(path: &std::path::Path, ext: &str, px: u32, left: &dyn Fn() -> bool) -> Option<Image> {
    use crate::plugins::vfs::contents;
    if !filemar_platform::thumbnail::is_image_ext(ext) {
        return None;
    }
    let copy = contents::local(path, contents::THUMBNAIL_MAX, left).ok().flatten()?;
    filemar_platform::thumbnail::image_thumbnail_as(&copy.file(), ext, px)
}

/// `left`: the list that asked shows another folder (a wait for a plugin ends).
fn run(platform: &dyn Platform, job: Job, left: &dyn Fn() -> bool) -> Output {
    use crate::plugins::providers;
    let image = match job {
        // A plugin's icon for the type comes first (asked once per type and size, like the system's).
        Job::Type { ext, dir, px } => {
            let provided = if dir { Ok(None) } else { providers::icon(&ext, px) };
            match provided {
                Ok(provided) => provided.or_else(|| platform.type_icon(&ext, dir, px)),
                Err(providers::Busy) => return busy(),
            }
        }
        Job::Item { path, px } => platform.item_icon(&path, px),
        Job::Program { program, px } => platform.program_icon(&program, px),
        Job::Thumb { path, px } => {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            match providers::thumbnail(&providers::About::file(&path, &ext, false), px, left) {
                Ok(provided) => provided.or_else(|| platform.thumbnail(&path, px)),
                Err(providers::Busy) => return busy(),
            }
        }
        Job::NodeThumb { path, ext, px, own } => {
            match providers::thumbnail(&providers::About::node(&path, &ext), px, left) {
                Ok(Some(provided)) => Some(provided),
                Ok(None) if own => node_thumbnail(&path, &ext, px, left),
                Ok(None) => None,
                Err(providers::Busy) => return busy(),
            }
        }
        Job::Folder { color, px } => platform.type_icon("", true, px).map(|i| recolor(i, color)),
        Job::TypeName { ext, dir } => return Output::Name(platform.type_name(&ext, dir)),
    };
    Output::Image(image.and_then(render_image))
}

/// The platform's RGBA image as a GPUI image (BGRA, as the sprite atlas wants it).
pub(super) fn render_image(mut image: Image) -> Option<(Arc<RenderImage>, u32, u32)> {
    let (w, h) = (image.width, image.height);
    if w == 0 || h == 0 || image.rgba.len() != (w as usize) * (h as usize) * 4 {
        return None;
    }
    for p in image.rgba.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(w, h, image.rgba)?;
    let frame = image::Frame::new(buffer);
    Some((Arc::new(RenderImage::new(smallvec::smallvec![frame])), w, h))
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
