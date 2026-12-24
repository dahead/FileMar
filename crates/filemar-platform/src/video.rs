//! Videos as the video folder view shows them: what [`crate::Videos`] takes and returns. A decoder the system
//! offers ([`VideoDecoder`]) tells a video's facts ([`VideoFacts`]), makes the stills of the hover preview as one
//! image ([`Storyboard`]) and plays a video as a stream of frames ([`VideoStream`], [`VideoFrame`]). Pixels are
//! BGRA with rows top to bottom and full opacity, the format GPUI's `RenderImage` takes, so nothing is converted
//! between decoder and screen.

use std::io;
use std::num::NonZeroU32;
use std::time::Duration;

/// A size in pixels, neither side zero: the size of a video's picture, or the size a decoder scales its frames to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameSize {
    width: NonZeroU32,
    height: NonZeroU32,
}

impl FrameSize {
    /// `None` when a side is zero.
    pub fn new(width: u32, height: u32) -> Option<FrameSize> {
        Some(FrameSize { width: NonZeroU32::new(width)?, height: NonZeroU32::new(height)? })
    }

    pub fn width(self) -> u32 {
        self.width.get()
    }

    pub fn height(self) -> u32 {
        self.height.get()
    }

    /// The bytes of one BGRA picture of this size; `None` when that is more than the address space holds.
    pub fn bgra_len(self) -> Option<usize> {
        let pixels = u64::from(self.width()) * u64::from(self.height());
        usize::try_from(pixels.checked_mul(4)?).ok()
    }

    /// The size a picture stored with this size is shown with: `pixel_shape` is the shape of a stored pixel, width
    /// to height (pixels that are not square show the picture wider or narrower than it is stored), `turn` the
    /// turn it is shown with, in degrees. `None` when that is no size.
    pub(crate) fn shown(self, pixel_shape: Option<(u32, u32)>, turn: i32) -> Option<FrameSize> {
        let (mut width, mut height) = (self.width(), self.height());
        if let Some((across, down)) = pixel_shape.filter(|&(across, down)| across > 0 && down > 0) {
            width = u32::try_from(u64::from(width) * u64::from(across) / u64::from(down)).ok()?;
        }
        if turn.rem_euclid(180) == 90 {
            (width, height) = (height, width);
        }
        FrameSize::new(width, height)
    }

    /// The size of `count` pictures of this size side by side; `None` when it is wider than a `u32`.
    fn strip(self, count: StillCount) -> Option<FrameSize> {
        FrameSize::new(self.width().checked_mul(count.get())?, self.height())
    }
}

/// A place in a video, as the time from its start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VideoPosition(Duration);

impl VideoPosition {
    pub const START: VideoPosition = VideoPosition(Duration::ZERO);

    pub fn after(from_start: Duration) -> VideoPosition {
        VideoPosition(from_start)
    }

    /// The place at `fraction` of a video `duration` long (0 the start, 1 the end; anything outside is clamped,
    /// not-a-number is the start).
    pub fn at_fraction(fraction: f32, duration: Duration) -> VideoPosition {
        let fraction = if fraction.is_nan() { 0.0 } else { fraction.clamp(0.0, 1.0) };
        VideoPosition(duration.mul_f32(fraction))
    }

    pub fn from_start(self) -> Duration {
        self.0
    }

    /// How far through a video `duration` long this place is, from 0 to 1 (0 for a video without length).
    pub fn fraction_of(self, duration: Duration) -> f32 {
        if duration.is_zero() { 0.0 } else { (self.0.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0) }
    }
}

/// What a decoder tells about a video without decoding it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoFacts {
    pub duration: Duration,
    /// The picture as it is shown (rotation and pixel shape applied).
    pub size: FrameSize,
}

/// One decoded picture of a video and its place there.
#[derive(Clone, PartialEq, Eq)]
pub struct VideoFrame {
    size: FrameSize,
    at: VideoPosition,
    bgra: Vec<u8>,
}

impl VideoFrame {
    /// `None` when `bgra` is not exactly one picture of `size`.
    pub fn new(size: FrameSize, at: VideoPosition, bgra: Vec<u8>) -> Option<VideoFrame> {
        (size.bgra_len() == Some(bgra.len())).then_some(VideoFrame { size, at, bgra })
    }

    pub fn size(&self) -> FrameSize {
        self.size
    }

    pub fn at(&self) -> VideoPosition {
        self.at
    }

    pub fn bgra(&self) -> &[u8] {
        &self.bgra
    }

    pub fn into_bgra(self) -> Vec<u8> {
        self.bgra
    }
}

impl std::fmt::Debug for VideoFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VideoFrame({}x{} at {:?})", self.size.width(), self.size.height(), self.at.from_start())
    }
}

/// How many stills a storyboard has, at least one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StillCount(NonZeroU32);

impl StillCount {
    /// `None` for zero.
    pub const fn new(count: u32) -> Option<StillCount> {
        match NonZeroU32::new(count) {
            Some(count) => Some(StillCount(count)),
            None => None,
        }
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }

    /// Which still, counted from 0, shows the place at `fraction` of the video (0 the start, 1 the end; anything
    /// outside is clamped).
    pub fn still_at(self, fraction: f32) -> u32 {
        let fraction = if fraction.is_nan() { 0.0 } else { fraction.clamp(0.0, 1.0) };
        // Truncation is the point: each still owns an equal part of the range, the last one includes 1.
        ((fraction * self.get() as f32) as u32).min(self.get() - 1)
    }

    /// The place still `index` (counted from 0) is taken from in a video `duration` long: the middle of the part
    /// of the video the still stands for.
    pub fn position_of(self, index: u32, duration: Duration) -> VideoPosition {
        let index = index.min(self.get() - 1);
        VideoPosition::at_fraction((index as f32 + 0.5) / self.get() as f32, duration)
    }
}

/// The stills of a video's hover preview, spread evenly over its length, as one image with the stills side by
/// side from the start on the left to the end on the right.
#[derive(Clone, PartialEq, Eq)]
pub struct Storyboard {
    still: FrameSize,
    stills: StillCount,
    bgra: Vec<u8>,
}

impl Storyboard {
    /// `None` when `bgra` is not exactly one picture of `stills` stills of size `still` side by side.
    pub fn new(still: FrameSize, stills: StillCount, bgra: Vec<u8>) -> Option<Storyboard> {
        let len = Storyboard::bgra_len(still, stills)?;
        (len == bgra.len()).then_some(Storyboard { still, stills, bgra })
    }

    /// The bytes of a storyboard of `stills` stills of size `still`; `None` when that is more than an image holds.
    pub fn bgra_len(still: FrameSize, stills: StillCount) -> Option<usize> {
        still.strip(stills)?.bgra_len()
    }

    /// The BGRA pixels of still `index` (counted from 0; the last one for a larger index), rows top to bottom.
    pub fn still_bgra(&self, index: u32) -> Vec<u8> {
        let index = index.min(self.stills.get() - 1) as usize;
        let (row, part) = (self.size().width() as usize * 4, self.still.width() as usize * 4);
        let mut out = Vec::with_capacity(part * self.still.height() as usize);
        for line in self.bgra.chunks_exact(row) {
            out.extend_from_slice(&line[index * part..(index + 1) * part]);
        }
        out
    }

    /// The size of one still.
    pub fn still(&self) -> FrameSize {
        self.still
    }

    pub fn stills(&self) -> StillCount {
        self.stills
    }

    /// The size of the whole image.
    pub fn size(&self) -> FrameSize {
        // `new` checked that the strip has a size.
        self.still.strip(self.stills).unwrap_or(self.still)
    }

    pub fn bgra(&self) -> &[u8] {
        &self.bgra
    }

    pub fn into_bgra(self) -> Vec<u8> {
        self.bgra
    }
}

impl std::fmt::Debug for Storyboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Storyboard({} x {}x{})", self.stills.get(), self.still.width(), self.still.height())
    }
}

/// A decoder of videos a system may offer. Which of them a system has, [`crate::Videos::decoders`] tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoDecoder {
    /// The `ffmpeg` and `ffprobe` programs (Linux, macOS).
    Ffmpeg,
    /// Media Foundation's source reader (Windows).
    MediaFoundation,
}

impl VideoDecoder {
    /// Every decoder filemar knows, whether this system has it or not.
    pub const ALL: [VideoDecoder; 2] = [VideoDecoder::Ffmpeg, VideoDecoder::MediaFoundation];

    /// The decoder's name as the user reads it (a product name, the same in every language).
    pub fn label(self) -> &'static str {
        match self {
            VideoDecoder::Ffmpeg => "FFmpeg",
            VideoDecoder::MediaFoundation => "Media Foundation",
        }
    }
}

/// Why a video's facts, storyboard or frames could not be had.
#[derive(Debug)]
pub enum VideoError {
    /// The system does not have the decoder asked for (the program is not installed).
    NoDecoder,
    /// The decoder cannot read this file: no video, a codec it lacks, a broken file.
    Unsupported,
    /// Reading the file or talking to the decoder failed.
    Io(io::Error),
}

impl From<io::Error> for VideoError {
    fn from(error: io::Error) -> VideoError {
        VideoError::Io(error)
    }
}

/// A playing video: its frames one after the other, without sound. Dropping it ends the decoder. Blocking: read it
/// on a thread of its own. A stream that is not read holds its decoder still, which is how playback pauses.
pub trait VideoStream: Send {
    /// The next frame; `None` after the last one.
    fn next_frame(&mut self) -> Result<Option<VideoFrame>, VideoError>;
}
