//! The video area with the `ffmpeg` and `ffprobe` programs ([`FfmpegVideos`]): `ffprobe` tells a video's facts,
//! one `ffmpeg` process makes the stills of the hover preview, and one writes a playing video's frames into a pipe
//! ([`FfmpegStream`]). All read only the video and write to their standard output, with a time limit; where the
//! programs are and how they are confined is the system's ([`FfmpegHost`]). A storyboard made once is kept in the
//! host's cache folder and read from there afterwards.

use super::bounded_child::{PipedChild, output_within};
use crate::areas::Videos;
use crate::common::storyboard_cache::{StoryboardCache, StoryboardKey};
use crate::video::{
    FrameSize, StillCount, Storyboard, VideoDecoder, VideoError, VideoFacts, VideoFrame, VideoPosition, VideoStream,
};
use filemar_fs::path::LocalPath;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const FFMPEG: &str = "ffmpeg";
const FFPROBE: &str = "ffprobe";
/// `ffprobe` reads a file's headers only; longer than this and the file or its drive hangs.
const FACTS_LIMIT: Duration = Duration::from_secs(10);
/// A storyboard takes about a second for a large 4K file from a fast disk.
const STORYBOARD_LIMIT: Duration = Duration::from_secs(30);
/// More than `ffprobe` ever writes for the few values asked.
const FACTS_MOST_BYTES: usize = 64 << 10;
/// The longest a playing video's next frame takes: the jump to a place far into a large file on a slow drive.
const FRAME_LIMIT: Duration = Duration::from_secs(15);
/// The frames a playing video shows in a second, whatever the file's own rate.
const PLAY_RATE: u64 = 30;

/// What a system knows about running `ffmpeg` and `ffprobe`.
pub(crate) trait FfmpegHost: Send + Sync {
    /// Whether `program` is installed.
    fn installed(&self, program: &str) -> bool;

    /// `program` reading the video `input`, in a sandbox where the system has one. The caller adds the arguments.
    fn reader(&self, program: &str, input: &Path) -> Command;

    /// Where the storyboards are kept on disk.
    fn storyboards(&self) -> PathBuf;
}

/// The videos as `ffmpeg` decodes them on the system `H`.
pub(crate) struct FfmpegVideos<H>(pub(crate) H);

impl<H: FfmpegHost> FfmpegVideos<H> {
    /// Whether this system can decode with `decoder` right now.
    fn has(&self, decoder: VideoDecoder) -> bool {
        match decoder {
            VideoDecoder::Ffmpeg => self.0.installed(FFMPEG) && self.0.installed(FFPROBE),
            VideoDecoder::MediaFoundation => false,
        }
    }
}

impl<H: FfmpegHost> Videos for FfmpegVideos<H> {
    fn storyboard_cache(&self) -> Option<filemar_fs::cache_folder::CacheFolder> {
        Some(filemar_fs::cache_folder::CacheFolder::at(self.0.storyboards()))
    }

    fn decoders(&self) -> Vec<VideoDecoder> {
        VideoDecoder::ALL.into_iter().filter(|&decoder| self.has(decoder)).collect()
    }

    fn facts(&self, decoder: VideoDecoder, path: &LocalPath) -> Result<VideoFacts, VideoError> {
        if !self.has(decoder) {
            return Err(VideoError::NoDecoder);
        }
        let mut command = self.0.reader(FFPROBE, path);
        command
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
            .arg("stream=width,height,sample_aspect_ratio,duration:stream_side_data=rotation:format=duration")
            .args(["-of", "flat", "-i"])
            .arg(path.as_os_str());
        let out = output_within(command, FACTS_LIMIT, FACTS_MOST_BYTES)?.ok_or(VideoError::Unsupported)?;
        Probe::read(&String::from_utf8_lossy(&out)).facts().ok_or(VideoError::Unsupported)
    }

    fn storyboard(
        &self,
        decoder: VideoDecoder,
        path: &LocalPath,
        facts: &VideoFacts,
        still: FrameSize,
        stills: StillCount,
    ) -> Result<Storyboard, VideoError> {
        if !self.has(decoder) {
            return Err(VideoError::NoDecoder);
        }
        let meta = std::fs::metadata(path)?;
        let key = StoryboardKey::of(path, &meta, still, stills);
        StoryboardCache::kept(cache(self.0.storyboards()).as_ref(), &key, || {
            make_storyboard(self.0.reader(FFMPEG, path), path, facts, still, stills)
        })
    }

    fn play(
        &self,
        decoder: VideoDecoder,
        path: &LocalPath,
        size: FrameSize,
        from: VideoPosition,
    ) -> Result<Box<dyn VideoStream>, VideoError> {
        if !self.has(decoder) {
            return Err(VideoError::NoDecoder);
        }
        Ok(Box::new(FfmpegStream::start(self.0.reader(FFMPEG, path), path, size, from)?))
    }
}

/// A playing video: one `ffmpeg` process that writes raw BGRA frames of one size at [`PLAY_RATE`] into a pipe. It
/// decodes as fast as the pipe is read, so a reader that waits holds it still. Dropping the stream stops it.
struct FfmpegStream {
    ffmpeg: PipedChild,
    size: FrameSize,
    /// The bytes of one frame.
    frame_len: usize,
    /// Where in the video the first frame is.
    from: VideoPosition,
    /// The frames read so far.
    read: u64,
}

impl FfmpegStream {
    /// Plays the video at `path` with `command`, an `ffmpeg` that may read it.
    fn start(
        mut command: Command,
        path: &Path,
        size: FrameSize,
        from: VideoPosition,
    ) -> Result<FfmpegStream, VideoError> {
        let frame_len = size.bgra_len().ok_or(VideoError::Unsupported)?;
        command.args(["-nostdin", "-v", "error", "-ss"]);
        command.arg(format!("{:.3}", from.from_start().as_secs_f64()));
        command.args(["-an", "-sn", "-dn", "-i"]).arg(path.as_os_str());
        // The rate first: frames that are not shown are not scaled.
        let (w, h) = (size.width(), size.height());
        command.arg("-vf").arg(format!("fps={PLAY_RATE},scale={w}:{h}:flags=fast_bilinear,setsar=1"));
        command.args(["-f", "rawvideo", "-pix_fmt", "bgra", "pipe:1"]);
        Ok(FfmpegStream { ffmpeg: PipedChild::start(command)?, size, frame_len, from, read: 0 })
    }
}

impl VideoStream for FfmpegStream {
    fn next_frame(&mut self) -> Result<Option<VideoFrame>, VideoError> {
        let mut bgra = vec![0u8; self.frame_len];
        if self.ffmpeg.fill_within(&mut bgra, FRAME_LIMIT)? < bgra.len() {
            // The video's end; a file `ffmpeg` cannot read ends before its first frame.
            return if self.read == 0 { Err(VideoError::Unsupported) } else { Ok(None) };
        }
        let since_first = Duration::from_nanos(self.read.saturating_mul(1_000_000_000) / PLAY_RATE);
        self.read += 1;
        let at = VideoPosition::after(self.from.from_start().saturating_add(since_first));
        VideoFrame::new(self.size, at, bgra).map(Some).ok_or(VideoError::Unsupported)
    }
}

/// The storyboards kept in `folder`; `None` when it cannot be made (then every storyboard is made anew).
fn cache(folder: PathBuf) -> Option<StoryboardCache> {
    use std::os::unix::fs::DirBuilderExt;
    // The user's alone: the stills show what the user's videos hold.
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
    Some(StoryboardCache::in_folder(folder))
}

/// Makes the stills with `command`, one `ffmpeg` process that may read the video at `path`: it opens the file once
/// per still, each time jumping to the key frame at the still's place and decoding that frame alone (key frames only
/// and one thread per still: decoding up to the exact place with every core takes many times longer), scales each to
/// `still` and sets them side by side.
fn make_storyboard(
    mut command: Command,
    path: &Path,
    facts: &VideoFacts,
    still: FrameSize,
    stills: StillCount,
) -> Result<Storyboard, VideoError> {
    command.args(["-nostdin", "-v", "error"]);
    let mut filter = String::new();
    for index in 0..stills.get() {
        let at = stills.position_of(index, facts.duration).from_start();
        command.args(["-threads", "1", "-skip_frame", "nokey", "-noaccurate_seek", "-ss"]);
        command.arg(format!("{:.3}", at.as_secs_f64()));
        command.args(["-an", "-sn", "-dn", "-i"]).arg(path.as_os_str());
        let (w, h) = (still.width(), still.height());
        filter.push_str(&format!("[{index}:v:0]scale={w}:{h}:flags=fast_bilinear,setsar=1[s{index}];"));
    }
    for index in 0..stills.get() {
        filter.push_str(&format!("[s{index}]"));
    }
    // One still alone has nothing to stand beside.
    filter.push_str(&match stills.get() {
        1 => "null".to_owned(),
        n => format!("hstack=inputs={n}"),
    });
    command.arg("-filter_complex").arg(filter);
    command.args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "bgra", "pipe:1"]);
    let len = Storyboard::bgra_len(still, stills).ok_or(VideoError::Unsupported)?;
    let pixels = output_within(command, STORYBOARD_LIMIT, len)?.ok_or(VideoError::Unsupported)?;
    Storyboard::new(still, stills, pixels).ok_or(VideoError::Unsupported)
}

/// What `ffprobe` told about a file's first video stream, each value as far as it was there.
#[derive(Debug, Default, PartialEq)]
struct Probe {
    width: Option<u32>,
    height: Option<u32>,
    /// The shape of a pixel, width to height.
    pixel_shape: Option<(u32, u32)>,
    /// The turn the picture is shown with, in degrees.
    rotation: Option<i32>,
    stream_duration: Option<Duration>,
    file_duration: Option<Duration>,
}

impl Probe {
    /// Reads `ffprobe`'s flat output: one `key=value` per line, texts in double quotes.
    fn read(text: &str) -> Probe {
        let mut probe = Probe::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim().trim_matches('"');
            match key.trim() {
                "streams.stream.0.width" => probe.width = value.parse().ok(),
                "streams.stream.0.height" => probe.height = value.parse().ok(),
                "streams.stream.0.sample_aspect_ratio" => {
                    probe.pixel_shape =
                        value.split_once(':').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                }
                "streams.stream.0.duration" => probe.stream_duration = seconds(value),
                "format.duration" => probe.file_duration = seconds(value),
                // The turn stands in one of the stream's side data entries, whose number varies.
                key if key.starts_with("streams.stream.0.side_data_list.") && key.ends_with(".rotation") => {
                    probe.rotation = value.parse::<f64>().ok().map(|degrees| degrees.round() as i32);
                }
                _ => {}
            }
        }
        probe
    }

    /// The video's facts; `None` without a video stream of a size or without a length.
    fn facts(&self) -> Option<VideoFacts> {
        let stored = FrameSize::new(self.width?, self.height?)?;
        let duration = self.stream_duration.or(self.file_duration).filter(|d| !d.is_zero())?;
        Some(VideoFacts { duration, size: stored.shown(self.pixel_shape, self.rotation.unwrap_or(0))? })
    }
}

/// A length in seconds as `ffprobe` writes it ("4072.020000"; "N/A" where it knows none).
fn seconds(text: &str) -> Option<Duration> {
    Duration::try_from_secs_f64(text.parse().ok()?).ok()
}
