//! The video area with Media Foundation ([`MediaFoundationVideos`]): its source reader tells a video's facts, makes
//! the stills of the hover preview (the key frame at each still's place) and plays a video as frames
//! ([`MediaFoundationStream`]), scaled and turned into BGRA by the reader's own video processor. Media Foundation
//! is loaded when first asked for ([`Library`]) and not linked: an edition of Windows without its media features
//! starts filemar all the same and offers no decoder. A file whose codec the system lacks is not read. A
//! storyboard made once is kept in the cache folder `filemar\storyboards` and read from there afterwards. Reading
//! has no time limit: the reader's calls do not return before the file answered.

use super::util::{WideString, ensure_com, win32_error};
use crate::areas::Videos;
use crate::common::storyboard_cache::{StoryboardCache, StoryboardKey};
use crate::video::{
    FrameSize, StillCount, Storyboard, VideoDecoder, VideoError, VideoFacts, VideoFrame, VideoPosition, VideoStream,
};
use filemar_fs::path::LocalPath;
use std::ffi::c_void;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFAttributes, IMFMediaBuffer, IMFMediaType, IMFSample, IMFSourceReader, MF_MT_DEFAULT_STRIDE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_MT_VIDEO_ROTATION, MF_PD_DURATION, MF_SOURCE_READER_ALL_STREAMS,
    MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
    MF_SOURCE_READERF_ERROR, MF_VERSION, MFMediaType_Video, MFSTARTUP_LITE, MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{GUID, HRESULT, Interface, PCSTR, PCWSTR, s, w};

/// The reader's name for a file's first video stream.
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
/// The frames a playing video shows in a second at most, whatever the file's own rate.
const PLAY_RATE: u32 = 30;
/// Media Foundation counts time in steps of 100 nanoseconds.
const TICK_NANOS: u64 = 100;

pub(super) struct MediaFoundationVideos;

impl Videos for MediaFoundationVideos {
    fn storyboard_cache(&self) -> Option<filemar_fs::cache_folder::CacheFolder> {
        cache_folder().map(filemar_fs::cache_folder::CacheFolder::at)
    }

    fn decoders(&self) -> Vec<VideoDecoder> {
        Library::get().map(|_| VideoDecoder::MediaFoundation).into_iter().collect()
    }

    fn facts(&self, decoder: VideoDecoder, path: &LocalPath) -> Result<VideoFacts, VideoError> {
        let reader = Library::of(decoder)?.open(path)?;
        facts_of(&reader).ok_or(VideoError::Unsupported)
    }

    fn storyboard(
        &self,
        decoder: VideoDecoder,
        path: &LocalPath,
        facts: &VideoFacts,
        still: FrameSize,
        stills: StillCount,
    ) -> Result<Storyboard, VideoError> {
        let library = Library::of(decoder)?;
        let meta = std::fs::metadata(path)?;
        let key = StoryboardKey::of(path, &meta, still, stills);
        StoryboardCache::kept(cache().as_ref(), &key, || make_storyboard(library, path, facts, still, stills))
    }

    fn play(
        &self,
        decoder: VideoDecoder,
        path: &LocalPath,
        size: FrameSize,
        from: VideoPosition,
    ) -> Result<Box<dyn VideoStream>, VideoError> {
        let frames = Frames::of(Library::of(decoder)?, path, size)?;
        frames.jump(from)?;
        Ok(Box::new(MediaFoundationStream { frames, from, next_from: from }))
    }
}

/// Where the storyboards are kept on disk (`None`: the system names no cache folder).
fn cache_folder() -> Option<std::path::PathBuf> {
    Some(dirs::cache_dir()?.join("filemar").join("storyboards"))
}

/// The storyboards on disk; `None` when their folder cannot be made (then every storyboard is made anew). The
/// folder is below the user's own application data, which other users cannot read.
fn cache() -> Option<StoryboardCache> {
    let folder = cache_folder()?;
    std::fs::create_dir_all(&folder).ok()?;
    Some(StoryboardCache::in_folder(folder))
}

/// A function of a loaded library before its signature is known.
type Loaded = unsafe extern "system" fn() -> isize;
type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
type CreateAttributes = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
type CreateMediaType = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CreateReader = unsafe extern "system" fn(PCWSTR, *mut c_void, *mut *mut c_void) -> HRESULT;

/// Media Foundation, loaded and started: the functions of its libraries filemar calls. Everything else goes
/// through the COM interfaces of the objects they make.
struct Library {
    create_attributes: CreateAttributes,
    create_media_type: CreateMediaType,
    create_reader: CreateReader,
}

impl Library {
    /// Media Foundation, if this Windows has it (loaded and started by the first call).
    fn get() -> Option<&'static Library> {
        // Process-wide: the libraries are loaded once and stay, and Media Foundation is started once.
        static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
        LIBRARY.get_or_init(Library::load).as_ref()
    }

    /// Media Foundation for a call that names `decoder`, with COM ready on the calling thread.
    fn of(decoder: VideoDecoder) -> Result<&'static Library, VideoError> {
        let library = match decoder {
            VideoDecoder::MediaFoundation => Library::get(),
            VideoDecoder::Ffmpeg => None,
        };
        library.filter(|_| ensure_com()).ok_or(VideoError::NoDecoder)
    }

    fn load() -> Option<Library> {
        // SAFETY: the names are constant texts; the libraries are looked for in the system folder only.
        let (platform, reading) = unsafe {
            (
                LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?,
                LoadLibraryExW(w!("mfreadwrite.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?,
            )
        };
        // SAFETY: each function is cast to the signature the Media Foundation headers declare for its name.
        let (startup, library) = unsafe {
            (
                std::mem::transmute::<Loaded, Startup>(function(platform, s!("MFStartup"))?),
                Library {
                    create_attributes: std::mem::transmute::<Loaded, CreateAttributes>(function(
                        platform,
                        s!("MFCreateAttributes"),
                    )?),
                    create_media_type: std::mem::transmute::<Loaded, CreateMediaType>(function(
                        platform,
                        s!("MFCreateMediaType"),
                    )?),
                    create_reader: std::mem::transmute::<Loaded, CreateReader>(function(
                        reading,
                        s!("MFCreateSourceReaderFromURL"),
                    )?),
                },
            )
        };
        // SAFETY: plain values; Media Foundation stays started for the life of the process.
        unsafe { startup(MF_VERSION, MFSTARTUP_LITE) }.ok().ok()?;
        Some(library)
    }

    fn attributes(&self) -> Result<IMFAttributes, VideoError> {
        let mut made = std::ptr::null_mut();
        // SAFETY: `made` takes the new object, whose reference `from_raw` then owns.
        unsafe {
            (self.create_attributes)(&mut made, 1).ok().map_err(refused)?;
            if made.is_null() { Err(VideoError::Unsupported) } else { Ok(IMFAttributes::from_raw(made)) }
        }
    }

    fn media_type(&self) -> Result<IMFMediaType, VideoError> {
        let mut made = std::ptr::null_mut();
        // SAFETY: `made` takes the new object, whose reference `from_raw` then owns.
        unsafe {
            (self.create_media_type)(&mut made).ok().map_err(refused)?;
            if made.is_null() { Err(VideoError::Unsupported) } else { Ok(IMFMediaType::from_raw(made)) }
        }
    }

    /// A reader of the file at `path` that reads its first video stream only, with the video processor that
    /// scales and converts what the decoder gives.
    fn open(&self, path: &Path) -> Result<IMFSourceReader, VideoError> {
        let attributes = self.attributes()?;
        let url = WideString::new(path)?;
        let mut made = std::ptr::null_mut();
        // SAFETY: `url` and `attributes` live through the call; `made` takes the new object, whose reference
        // `from_raw` then owns. The other calls pass plain values to that object.
        unsafe {
            attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).map_err(refused)?;
            (self.create_reader)(url.as_pcwstr(), attributes.as_raw(), &mut made).ok().map_err(refused)?;
            if made.is_null() {
                return Err(VideoError::Unsupported);
            }
            let reader = IMFSourceReader::from_raw(made);
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(refused)?;
            reader.SetStreamSelection(VIDEO, true).map_err(refused)?;
            Ok(reader)
        }
    }
}

/// The function `name` of the loaded library `module`.
///
/// # Safety
/// `module` is a loaded library.
unsafe fn function(module: HMODULE, name: PCSTR) -> Option<Loaded> {
    // SAFETY: the caller's `module` is loaded, `name` is a constant text.
    unsafe { GetProcAddress(module, name) }
}

/// Why Media Foundation refused: a failure of the file system as such, everything else as a file it cannot read
/// (no video, a codec the system lacks, a broken file).
fn refused(error: windows::core::Error) -> VideoError {
    // The Win32 errors among the HRESULTs: the file is gone, locked or not to be read.
    if error.code().0 as u32 & 0xFFFF_0000 == 0x8007_0000 {
        VideoError::Io(win32_error(&error))
    } else {
        VideoError::Unsupported
    }
}

/// Two numbers as Media Foundation packs them into one attribute.
fn packed(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

fn unpacked(both: u64) -> (u32, u32) {
    ((both >> 32) as u32, both as u32)
}

/// The facts of the video `reader` reads; `None` without a video stream of a size or without a length.
fn facts_of(reader: &IMFSourceReader) -> Option<VideoFacts> {
    // SAFETY: the calls read attributes of live objects into values and a buffer of the size named.
    unsafe {
        let length = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok()?;
        let duration = Duration::from_nanos(u64::try_from(&length).ok()?.checked_mul(TICK_NANOS)?);
        let native = reader.GetNativeMediaType(VIDEO, 0).ok()?;
        // The part of the stored picture that is shown (coded pictures are padded to whole blocks): an
        // `MFVideoArea`, whose last two numbers are the width and height.
        let mut area = [0u8; 16];
        let stored = match native.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None) {
            Ok(()) => {
                let side =
                    |at: usize| u32::try_from(i32::from_le_bytes([area[at], area[at + 1], area[at + 2], area[at + 3]]));
                (side(8).ok()?, side(12).ok()?)
            }
            Err(_) => unpacked(native.GetUINT64(&MF_MT_FRAME_SIZE).ok()?),
        };
        let pixel_shape = native.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).ok().map(unpacked);
        let turn = native.GetUINT32(&MF_MT_VIDEO_ROTATION).ok().and_then(|degrees| i32::try_from(degrees).ok());
        let size = FrameSize::new(stored.0, stored.1)?.shown(pixel_shape, turn.unwrap_or(0))?;
        (!duration.is_zero()).then_some(VideoFacts { duration, size })
    }
}

/// A video's frames as BGRA pictures of one size, read one after the other from a place chosen by [`Self::jump`].
struct Frames {
    reader: IMFSourceReader,
    /// The size of the pictures the reader gives.
    size: FrameSize,
    /// How far a picture's rows are apart in a buffer that does not tell (negative: the last row comes first).
    stride: i32,
}

// SAFETY: Media Foundation's objects are free-threaded: the source reader and the samples and buffers it gives
// may be used from any thread, one call at a time, which `&mut` and ownership see to.
unsafe impl Send for Frames {}

impl Frames {
    /// The frames of the video at `path`, scaled to `size` with square pixels.
    fn of(library: &Library, path: &Path, size: FrameSize) -> Result<Frames, VideoError> {
        let reader = library.open(path)?;
        let wanted = library.media_type()?;
        // SAFETY: the calls set and read attributes of live objects by value.
        unsafe {
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(refused)?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(refused)?;
            wanted.SetUINT64(&MF_MT_FRAME_SIZE, packed(size.width(), size.height())).map_err(refused)?;
            wanted.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, packed(1, 1)).map_err(refused)?;
            // Refused where the system has no decoder for the file's codec.
            reader.SetCurrentMediaType(VIDEO, None, &wanted).map_err(refused)?;
        }
        let (given, stride) = Frames::format(&reader)?;
        if given != size {
            return Err(VideoError::Unsupported);
        }
        Ok(Frames { reader, size, stride })
    }

    /// The size and stride of the pictures `reader` gives now.
    fn format(reader: &IMFSourceReader) -> Result<(FrameSize, i32), VideoError> {
        // SAFETY: the calls read attributes of live objects into values.
        unsafe {
            let current = reader.GetCurrentMediaType(VIDEO).map_err(refused)?;
            let (width, height) = unpacked(current.GetUINT64(&MF_MT_FRAME_SIZE).map_err(refused)?);
            let size = FrameSize::new(width, height).ok_or(VideoError::Unsupported)?;
            // The attribute holds a signed number; without it the rows follow each other top to bottom.
            let stride = current.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(width.saturating_mul(4) as i32, |s| s as i32);
            Ok((size, stride))
        }
    }

    /// Reading goes on at the key frame at or before `to`.
    fn jump(&self, to: VideoPosition) -> Result<(), VideoError> {
        let ticks = i64::try_from(to.from_start().as_nanos() / u128::from(TICK_NANOS)).unwrap_or(i64::MAX);
        let place = PROPVARIANT::from(ticks);
        // SAFETY: the time format (none: Media Foundation's ticks) and `place` live through the call.
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &place) }.map_err(refused)
    }

    /// The next frame and its place in the video, still as the reader's sample; `None` at the video's end.
    fn next(&mut self) -> Result<Option<(VideoPosition, IMFSample)>, VideoError> {
        loop {
            let (mut flags, mut ticks, mut sample) = (0u32, 0i64, None);
            // SAFETY: the three values live through the call, which blocks until the sample is decoded.
            unsafe { self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ticks), Some(&mut sample)) }
                .map_err(refused)?;
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err(VideoError::Unsupported);
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(None);
            }
            // The stream changed its format on the way: the pictures must stay what was asked for.
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                let (given, stride) = Frames::format(&self.reader)?;
                if given != self.size {
                    return Err(VideoError::Unsupported);
                }
                self.stride = stride;
            }
            // No sample: a gap in the stream, the next read goes on behind it.
            if let Some(sample) = sample {
                let at = Duration::from_nanos(u64::try_from(ticks).unwrap_or(0).saturating_mul(TICK_NANOS));
                return Ok(Some((VideoPosition::after(at), sample)));
            }
        }
    }

    /// The picture of `sample` as BGRA pixels, rows top to bottom, fully opaque.
    fn pixels(&self, sample: &IMFSample) -> Result<Vec<u8>, VideoError> {
        let row = self.size.width() as usize * 4;
        let rows = self.size.height() as usize;
        let mut pixels = vec![0u8; self.size.bgra_len().ok_or(VideoError::Unsupported)?];
        // SAFETY: the sample's buffer is live until dropped and locked while its bytes are read.
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer().map_err(refused)?;
            match buffer.cast::<IMF2DBuffer>() {
                Ok(picture) => copy_picture(&picture, &mut pixels, row, rows)?,
                Err(_) => copy_bytes(&buffer, self.stride, &mut pixels, row, rows)?,
            }
        }
        // The fourth byte of a pixel is not defined in this format.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = u8::MAX;
        }
        Ok(pixels)
    }
}

/// Copies the `rows` rows of `row` bytes of a picture buffer into `pixels`, top to bottom.
///
/// # Safety
/// `picture` holds a picture of at least `rows` rows.
unsafe fn copy_picture(picture: &IMF2DBuffer, pixels: &mut [u8], row: usize, rows: usize) -> Result<(), VideoError> {
    let (mut top, mut pitch) = (std::ptr::null_mut::<u8>(), 0i32);
    // SAFETY: the lock gives the top row and the distance from one row to the next (negative where the buffer
    // stores the picture bottom up); each row is at least as long as that distance, checked against `row`.
    unsafe {
        picture.Lock2D(&mut top, &mut pitch).map_err(refused)?;
        let fits = !top.is_null() && pitch.unsigned_abs() as usize >= row;
        if fits {
            for (index, line) in pixels.chunks_exact_mut(row).take(rows).enumerate() {
                let from = top.offset(index as isize * pitch as isize);
                std::ptr::copy_nonoverlapping(from, line.as_mut_ptr(), row);
            }
        }
        let _ = picture.Unlock2D();
        if fits { Ok(()) } else { Err(VideoError::Unsupported) }
    }
}

/// Copies the `rows` rows of `row` bytes of a plain buffer, whose rows are `stride` bytes apart, into `pixels`,
/// top to bottom.
///
/// # Safety
/// `buffer` is a live media buffer.
unsafe fn copy_bytes(
    buffer: &IMFMediaBuffer,
    stride: i32,
    pixels: &mut [u8],
    row: usize,
    rows: usize,
) -> Result<(), VideoError> {
    let (mut start, mut len) = (std::ptr::null_mut::<u8>(), 0u32);
    let step = stride.unsigned_abs() as usize;
    // SAFETY: the lock gives the buffer's bytes and how many are valid; every row read lies within them, checked
    // before the first one is read.
    unsafe {
        buffer.Lock(&mut start, None, Some(&mut len)).map_err(refused)?;
        let fits = !start.is_null() && step >= row && rows > 0 && (len as usize) >= step * (rows - 1) + row;
        if fits {
            let bytes = std::slice::from_raw_parts(start, len as usize);
            for (index, line) in pixels.chunks_exact_mut(row).take(rows).enumerate() {
                // A negative stride: the picture is stored bottom up.
                let stored = if stride < 0 { rows - 1 - index } else { index };
                line.copy_from_slice(&bytes[stored * step..stored * step + row]);
            }
        }
        let _ = buffer.Unlock();
        if fits { Ok(()) } else { Err(VideoError::Unsupported) }
    }
}

/// Makes the stills with one reader: for each still it jumps to the key frame at the still's place and takes the
/// first picture decoded there, scaled to `still`, and sets them side by side. Where the video ends before a still
/// (a jump close to its end), the still before it stands in.
fn make_storyboard(
    library: &Library,
    path: &Path,
    facts: &VideoFacts,
    still: FrameSize,
    stills: StillCount,
) -> Result<Storyboard, VideoError> {
    let mut frames = Frames::of(library, path, still)?;
    let part = still.width() as usize * 4;
    let line = part * stills.get() as usize;
    let mut strip = vec![0u8; Storyboard::bgra_len(still, stills).ok_or(VideoError::Unsupported)?];
    let mut last: Option<Vec<u8>> = None;
    for index in 0..stills.get() as usize {
        frames.jump(stills.position_of(index as u32, facts.duration))?;
        if let Some((_, sample)) = frames.next()? {
            last = Some(frames.pixels(&sample)?);
        }
        let picture = last.as_ref().ok_or(VideoError::Unsupported)?;
        for (to, from) in strip.chunks_exact_mut(line).zip(picture.chunks_exact(part)) {
            to[index * part..(index + 1) * part].copy_from_slice(from);
        }
    }
    Storyboard::new(still, stills, strip).ok_or(VideoError::Unsupported)
}

/// A playing video: the reader's frames from the place asked for on, at most [`PLAY_RATE`] in a second. The
/// reader decodes only when a frame is asked for, so a stream that is not read holds it still.
struct MediaFoundationStream {
    frames: Frames,
    /// The place playback was asked from: the reader starts at the key frame before it.
    from: VideoPosition,
    /// The earliest place of the next frame handed on.
    next_from: VideoPosition,
}

impl VideoStream for MediaFoundationStream {
    fn next_frame(&mut self) -> Result<Option<VideoFrame>, VideoError> {
        if !ensure_com() {
            return Err(VideoError::NoDecoder);
        }
        // A quarter of a frame's time of slack: a file of exactly the play rate loses no frame to rounding.
        let slack = Duration::from_nanos(250_000_000 / u64::from(PLAY_RATE));
        loop {
            let Some((at, sample)) = self.frames.next()? else { return Ok(None) };
            // Frames between the key frame and the place asked for, and those a faster file has too many.
            if at < self.from || at.from_start() + slack < self.next_from.from_start() {
                continue;
            }
            self.next_from =
                VideoPosition::after(at.from_start() + Duration::from_nanos(1_000_000_000 / u64::from(PLAY_RATE)));
            let pixels = self.frames.pixels(&sample)?;
            return VideoFrame::new(self.frames.size, at, pixels).map(Some).ok_or(VideoError::Unsupported);
        }
    }
}
