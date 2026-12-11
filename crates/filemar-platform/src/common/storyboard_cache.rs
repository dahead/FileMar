//! The stills of videos kept on disk ([`StoryboardCache`]): making a video's storyboard takes a second or more, so
//! each one is stored as a PNG file in a folder of the system's cache and read from there the next time. A file's
//! name is made from what the stills were made of ([`StoryboardKey`]: the video's path, its time and size, the
//! stills' size and number), so a video that changed gets new stills and the old file ages out: the folder keeps
//! the newest [`MOST_FILES`] only.

use crate::video::{FrameSize, StillCount, Storyboard, VideoError};
use image::ImageEncoder as _;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use std::fs::Metadata;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The files the folder keeps; more than that, and the oldest go (a storyboard is about a megabyte).
const MOST_FILES: usize = 300;

/// What a storyboard was made of, as the name of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoryboardKey {
    file_name: String,
    still: FrameSize,
    stills: StillCount,
}

impl StoryboardKey {
    /// The key of `stills` stills of size `still` of the video at `path` as `meta` describes it.
    pub(crate) fn of(path: &Path, meta: &Metadata, still: FrameSize, stills: StillCount) -> StoryboardKey {
        let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        let mut hash = Fnv::new();
        hash.write(path.as_os_str().as_encoded_bytes());
        // A byte no path holds ends the path, so no other path and numbers give the same bytes.
        hash.write(&[0]);
        hash.write(&modified.to_le_bytes());
        hash.write(&meta.len().to_le_bytes());
        hash.write(&still.width().to_le_bytes());
        hash.write(&still.height().to_le_bytes());
        hash.write(&stills.get().to_le_bytes());
        StoryboardKey { file_name: format!("{:016x}.png", hash.0), still, stills }
    }
}

/// FNV-1a over 64 bits: the same name for the same key in every run and version, which the standard library's
/// hasher does not promise.
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// The storyboards on disk, in `folder` (which exists and is the user's alone).
pub(crate) struct StoryboardCache {
    folder: PathBuf,
}

impl StoryboardCache {
    pub(crate) fn in_folder(folder: PathBuf) -> StoryboardCache {
        StoryboardCache { folder }
    }

    /// The stored storyboard of `key`, if there is one and it is whole.
    pub(crate) fn load(&self, key: &StoryboardKey) -> Option<Storyboard> {
        let data = std::fs::read(self.folder.join(&key.file_name)).ok()?;
        let image = image::load_from_memory_with_format(&data, image::ImageFormat::Png).ok()?.into_rgba8();
        let mut pixels = image.into_raw();
        swap_red_blue(&mut pixels);
        // A picture of another size (a half-written or foreign file) is no storyboard of this key.
        Storyboard::new(key.still, key.stills, pixels)
    }

    /// Stores `board` for `key` (written to a temporary file and renamed, so a reader never sees half a file) and
    /// drops the oldest files beyond what the folder keeps. A storyboard that cannot be stored is made again the
    /// next time.
    pub(crate) fn store(&self, key: &StoryboardKey, board: &Storyboard) {
        let target = self.folder.join(&key.file_name);
        let part = target.with_extension("png.part");
        if write_png(&part, board).and_then(|()| std::fs::rename(&part, &target)).is_err() {
            let _ = std::fs::remove_file(&part);
            return;
        }
        self.trim();
    }

    /// The storyboard of `key`: the stored one, else what `make` makes, which is stored then. Without a cache
    /// (its folder could not be made) every storyboard is made anew.
    pub(crate) fn kept(
        cache: Option<&StoryboardCache>,
        key: &StoryboardKey,
        make: impl FnOnce() -> Result<Storyboard, VideoError>,
    ) -> Result<Storyboard, VideoError> {
        if let Some(board) = cache.and_then(|cache| cache.load(key)) {
            return Ok(board);
        }
        let board = make()?;
        if let Some(cache) = cache {
            cache.store(key, &board);
        }
        Ok(board)
    }

    /// Removes the oldest files beyond [`MOST_FILES`].
    fn trim(&self) {
        let Ok(entries) = std::fs::read_dir(&self.folder) else { return };
        let mut files: Vec<(SystemTime, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
            .collect();
        if files.len() <= MOST_FILES {
            return;
        }
        files.sort_unstable();
        let extra = files.len() - MOST_FILES;
        for (_, path) in files.into_iter().take(extra) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn write_png(path: &Path, board: &Storyboard) -> std::io::Result<()> {
    let mut pixels = board.bgra().to_vec();
    swap_red_blue(&mut pixels);
    let size = board.size();
    let file = BufWriter::new(std::fs::File::create(path)?);
    // Fast: the file is written while the user waits for the stills, and read far more often than written.
    PngEncoder::new_with_quality(file, CompressionType::Fast, FilterType::Sub)
        .write_image(&pixels, size.width(), size.height(), image::ExtendedColorType::Rgba8)
        .map_err(std::io::Error::other)
}

/// BGRA to RGBA and back: the two differ in the order of red and blue only.
fn swap_red_blue(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}
