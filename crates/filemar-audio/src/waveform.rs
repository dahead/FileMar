//! A track's loudness over its length ([`Waveform`]): the whole file is decoded once ([`Waveform::of`]), which
//! takes a moment, so the result is kept as a small file in a folder of the system's cache ([`WaveformCache`],
//! `filemar/waveforms`) and read from there the next time. A file's name is made from the track's path, time
//! and size, so a track that changed gets a new waveform and the old file ages out: the folder keeps the newest
//! [`MOST_FILES`] only. Blocking: worker threads only.

use crate::AudioError;
use filemar_fs::path::LocalPath;
use rodio::{Decoder, Source as _};
use std::fs::{File, Metadata};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The parts a track's length is cut into.
const PARTS: usize = 512;
/// The frames whose loudest sample is kept while decoding, before the track's length is known.
const BLOCK: usize = 1024;
/// How a waveform's file starts.
const MAGIC: &[u8; 4] = b"FMW1";
/// The files the folder keeps; more than that, and the oldest go (a waveform is half a kilobyte).
const MOST_FILES: usize = 5000;

/// A track's loudness in [`PARTS`] equal parts of its length, each from 0 (silence) to 255 (the track's loudest
/// place).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waveform(Box<[u8]>);

impl Waveform {
    /// Decodes the track at `path` from its start to its end.
    pub fn of(path: &LocalPath) -> Result<Waveform, AudioError> {
        let decoder = Decoder::try_from(File::open(path.as_path())?).map_err(|_| AudioError::Unsupported)?;
        let block = BLOCK * usize::from(decoder.channels().get());
        // The loudest sample of every block.
        let mut blocks: Vec<f32> = Vec::new();
        let (mut loudest, mut filled) = (0f32, 0usize);
        for sample in decoder {
            loudest = loudest.max(sample.abs());
            filled += 1;
            if filled == block {
                blocks.push(loudest);
                (loudest, filled) = (0.0, 0);
            }
        }
        if filled > 0 {
            blocks.push(loudest);
        }
        let top = blocks.iter().copied().fold(0f32, f32::max);
        if blocks.is_empty() || top <= 0.0 {
            // Nothing decoded, or silence throughout: a flat line.
            return if blocks.is_empty() { Err(AudioError::Unsupported) } else { Ok(Waveform(vec![0; PARTS].into())) };
        }
        let parts = (0..PARTS).map(|part| {
            let from = part * blocks.len() / PARTS;
            let to = ((part + 1) * blocks.len() / PARTS).max(from + 1).min(blocks.len());
            let loudest = blocks[from.min(blocks.len() - 1)..to].iter().copied().fold(0f32, f32::max);
            (loudest / top * 255.0).round() as u8
        });
        Ok(Waveform(parts.collect()))
    }

    /// The loudness in `count` equal parts of the track's length, each from 0 to 1: the loudest of what falls
    /// into the part.
    pub fn bars(&self, count: usize) -> impl Iterator<Item = f32> + '_ {
        let parts = &self.0;
        (0..count).map(move |bar| {
            let from = (bar * parts.len() / count).min(parts.len() - 1);
            let to = ((bar + 1) * parts.len() / count).clamp(from + 1, parts.len());
            f32::from(parts[from..to].iter().copied().max().unwrap_or(0)) / 255.0
        })
    }

    /// The waveform a cache file holds, if the bytes are one.
    fn from_file(bytes: &[u8]) -> Option<Waveform> {
        let parts = bytes.strip_prefix(MAGIC)?;
        (parts.len() == PARTS).then(|| Waveform(parts.into()))
    }

    fn to_file(&self) -> Vec<u8> {
        [MAGIC.as_slice(), &self.0].concat()
    }
}

/// The waveforms on disk, in a folder that exists.
pub struct WaveformCache {
    folder: PathBuf,
}

impl WaveformCache {
    /// Where the waveforms are kept (`None`: the system names no cache folder).
    fn folder() -> Option<PathBuf> {
        Some(dirs::cache_dir()?.join("filemar").join("waveforms"))
    }

    /// The waveforms on disk as files that can be made again, for emptying them.
    pub fn kept() -> Option<filemar_fs::cache_folder::CacheFolder> {
        Self::folder().map(filemar_fs::cache_folder::CacheFolder::at)
    }

    /// The cache in the system's cache folder; `None` when the folder cannot be made (then every waveform is
    /// made anew).
    pub fn open() -> Option<WaveformCache> {
        let folder = Self::folder()?;
        std::fs::create_dir_all(&folder).ok()?;
        Some(WaveformCache { folder })
    }

    /// The waveform of the track at `path`: the stored one, else it is made and stored. Without a `cache` it is
    /// made anew.
    pub fn waveform(cache: Option<&WaveformCache>, path: &LocalPath) -> Result<Waveform, AudioError> {
        let file = cache.zip(std::fs::metadata(path.as_path()).ok()).map(|(cache, meta)| cache.file_of(path, &meta));
        if let Some(wave) =
            file.as_ref().and_then(|file| std::fs::read(file).ok()).and_then(|b| Waveform::from_file(&b))
        {
            return Ok(wave);
        }
        let wave = Waveform::of(path)?;
        if let Some((cache, file)) = cache.zip(file) {
            cache.store(file, &wave);
        }
        Ok(wave)
    }

    /// The file of the track at `path` as `meta` describes it.
    fn file_of(&self, path: &LocalPath, meta: &Metadata) -> PathBuf {
        let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        let mut hash = Fnv::new();
        hash.write(path.as_os_str().as_encoded_bytes());
        // A byte no path holds ends the path, so no other path and numbers give the same bytes.
        hash.write(&[0]);
        hash.write(&modified.to_le_bytes());
        hash.write(&meta.len().to_le_bytes());
        self.folder.join(format!("{:016x}.wave", hash.0))
    }

    /// Writes `wave` to `file` (to a temporary file that is renamed, so a reader never sees half a file) and
    /// drops the oldest files beyond what the folder keeps. A waveform that cannot be stored is made again the
    /// next time.
    fn store(&self, file: PathBuf, wave: &Waveform) {
        let part = file.with_extension("wave.part");
        if std::fs::write(&part, wave.to_file()).and_then(|()| std::fs::rename(&part, &file)).is_err() {
            let _ = std::fs::remove_file(&part);
            return;
        }
        self.trim();
    }

    /// Removes the oldest files beyond [`MOST_FILES`].
    fn trim(&self) {
        let Ok(entries) = std::fs::read_dir(&self.folder) else { return };
        let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        if files.len() <= MOST_FILES {
            return;
        }
        let age =
            |path: &PathBuf| std::fs::metadata(path).and_then(|meta| meta.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        files.sort_by_cached_key(age);
        let extra = files.len() - MOST_FILES;
        for path in files.into_iter().take(extra) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// FNV-1a over 64 bits: the same name for the same track in every run and version, which the standard library's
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
