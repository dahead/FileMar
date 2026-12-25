//! Facts for the "Dimensions" and "Duration" columns, read from the file headers only (a few KB, never the
//! whole file): the pixel size of images (`imagesize`, a photo's as it is turned for viewing) and videos (`tkhd`), and the playing time of MP4 / MOV /
//! M4A (the `mvhd` box), WAV, FLAC and MP3 (the Xing / Info frame count, else the bit rate of a constant bit
//! rate file).

use crate::listing::Ext;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

/// A kind of file whose header says its pixel size or its playing time, told by the extension once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaFormat {
    /// A picture: its pixel size.
    Image,
    /// MP4, MOV, M4A, 3GP: the playing time and, for a video, the pixel size.
    Mp4,
    Wav,
    Flac,
    Mp3,
}

impl MediaFormat {
    /// The format of files with the extension `ext`; `None` for files without media facts.
    pub fn of(ext: &Ext) -> Option<MediaFormat> {
        Some(match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ico" | "heic" | "heif" | "avif"
            | "psd" | "tga" | "exr" => MediaFormat::Image,
            "mp4" | "m4v" | "m4a" | "mov" | "3gp" => MediaFormat::Mp4,
            "wav" => MediaFormat::Wav,
            "flac" => MediaFormat::Flac,
            "mp3" => MediaFormat::Mp3,
            _ => return None,
        })
    }
}

/// A pixel size, of a photo as it is shown: turned as its camera noted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dimensions {
    pub width: u32,
    pub height: u32,
}

impl Dimensions {
    /// The size after a quarter turn.
    fn turned(self) -> Dimensions {
        Dimensions { width: self.height, height: self.width }
    }
}

/// What the header of a media file says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MediaInfo {
    pub dimensions: Option<Dimensions>,
    pub duration: Option<Duration>,
}

/// The facts of the file `path` of `format`; empty when the header cannot be read.
pub fn read(path: &Path, format: MediaFormat) -> MediaInfo {
    let open = || File::open(path).ok().map(|file| BufReader::with_capacity(16 * 1024, file));
    let (seconds, dimensions) = match format {
        MediaFormat::Image => {
            let size = imagesize::size(path).ok();
            let size = size.map(|s| Dimensions { width: s.width as u32, height: s.height as u32 });
            let on_its_side = || open().and_then(|mut r| jpeg_on_its_side(&mut r)).unwrap_or(false);
            (None, size.map(|size| if on_its_side() { size.turned() } else { size }))
        }
        MediaFormat::Mp4 => open().map_or((None, None), |mut r| mp4(&mut r)),
        MediaFormat::Wav => (open().and_then(|mut r| wav(&mut r)), None),
        MediaFormat::Flac => (open().and_then(|mut r| flac(&mut r)), None),
        MediaFormat::Mp3 => (open().and_then(|mut r| mp3(&mut r)), None),
    };
    let duration = seconds.filter(|s| *s > 0.0).and_then(|s| Duration::try_from_secs_f64(s).ok());
    MediaInfo { dimensions, duration }
}

/// "1:02:03" or "2:03".
pub fn format_duration(duration: Duration, out: &mut String) {
    use std::fmt::Write as _;
    let s = duration.as_secs_f64().round() as u64;
    let _ = if s >= 3600 {
        write!(out, "{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        write!(out, "{}:{:02}", s / 60, s % 60)
    };
}

/// Whether a JPEG photo is to be shown a quarter turn from how its pixels lie: its Exif orientation is one of the
/// four turned ones (5 to 8). `None`: not a JPEG file, or it says nothing.
fn jpeg_on_its_side(r: &mut (impl Read + Seek)) -> Option<bool> {
    const START: [u8; 2] = [0xff, 0xd8];
    const APP1: u8 = 0xe1;
    const SCAN: u8 = 0xda;
    if read_n::<2>(r).ok()? != START {
        return None;
    }
    loop {
        let [mark, kind, high, low] = read_n::<4>(r).ok()?;
        let len = u16::from_be_bytes([high, low]).checked_sub(2)?;
        if mark != 0xff || kind == SCAN {
            return None;
        }
        if kind == APP1 {
            let mut segment = vec![0; usize::from(len)];
            r.read_exact(&mut segment).ok()?;
            if let Some(tiff) = segment.strip_prefix(b"Exif\0\0") {
                return exif_orientation(tiff).map(|orientation| (5..=8).contains(&orientation));
            }
        } else {
            r.seek_relative(i64::from(len)).ok()?;
        }
    }
}

/// The orientation tag in the first directory of the TIFF block `tiff`.
fn exif_orientation(tiff: &[u8]) -> Option<u16> {
    const ORIENTATION: u16 = 0x0112;
    const ENTRY: usize = 12;
    let big = match tiff.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let short = |at: usize| {
        let b = [*tiff.get(at)?, *tiff.get(at.checked_add(1)?)?];
        Some(if big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    };
    let first = tiff.get(4..8)?;
    let directory = if big { u32_be(first) } else { u32_le(first) } as usize;
    let entries = directory.checked_add(2)?;
    (0..usize::from(short(directory)?))
        .map(|i| entries.saturating_add(i * ENTRY))
        .find(|&entry| short(entry) == Some(ORIENTATION))
        .and_then(|entry| short(entry.checked_add(8)?))
}

fn u32_be(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn read_n<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0u8; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

/// The movie header's duration (`moov/mvhd`) and the size of the first video track (`moov/trak/tkhd`): boxes
/// are walked by their sizes, so the media data in between is skipped, not read.
fn mp4(r: &mut (impl Read + Seek)) -> (Option<f64>, Option<Dimensions>) {
    let (mut duration, mut size) = (None, None);
    let mut end = u64::MAX;
    for _ in 0..4096 {
        let Some(start) = r.stream_position().ok().filter(|&s| s < end) else { break };
        let Ok(head) = read_n::<8>(r) else { break };
        let (mut len, kind) = (u64::from(u32_be(&head)), [head[4], head[5], head[6], head[7]]);
        let mut header = 8;
        if len == 1 {
            let Ok(large) = read_n::<8>(r) else { break };
            len = u64::from_be_bytes(large);
            header = 16;
        }
        let box_end = if len == 0 { end } else { start.saturating_add(len) };
        match &kind {
            // Containers: walk into them.
            b"moov" | b"trak" => {
                if &kind == b"moov" {
                    end = box_end;
                }
                continue;
            }
            b"mvhd" => duration = mvhd(r),
            b"tkhd" if size.is_none() => size = tkhd(r).filter(|d| d.width > 0 && d.height > 0),
            _ => {}
        }
        if len != 0 && len < header {
            break;
        }
        if duration.is_some() && size.is_some() || r.seek(SeekFrom::Start(box_end)).is_err() {
            break;
        }
    }
    (duration, size)
}

fn mvhd(r: &mut impl Read) -> Option<f64> {
    let version = read_n::<4>(r).ok()?[0];
    let (scale, duration) = if version == 1 {
        let b = read_n::<28>(r).ok()?;
        (u32_be(&b[16..20]), u64::from_be_bytes(b[20..28].try_into().ok()?))
    } else {
        let b = read_n::<16>(r).ok()?;
        (u32_be(&b[8..12]), u64::from(u32_be(&b[12..16])))
    };
    (scale > 0).then(|| duration as f64 / f64::from(scale))
}

/// Width and height of a track (16.16 fixed point at the end of `tkhd`; 0 × 0 for sound tracks).
fn tkhd(r: &mut impl Read) -> Option<Dimensions> {
    let version = read_n::<4>(r).ok()?[0];
    // After version and flags: 80 bytes, or 92 with the 64-bit times of version 1; width and height end it.
    let mut b = [0u8; 92];
    let n = if version == 1 { 92 } else { 80 };
    r.read_exact(&mut b[..n]).ok()?;
    Some(Dimensions { width: u32_be(&b[n - 8..n - 4]) >> 16, height: u32_be(&b[n - 4..n]) >> 16 })
}

/// Data bytes divided by the byte rate of the `fmt ` chunk.
fn wav(r: &mut (impl Read + Seek)) -> Option<f64> {
    let head = read_n::<12>(r).ok()?;
    if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return None;
    }
    let mut byte_rate = 0u32;
    for _ in 0..64 {
        let chunk = read_n::<8>(r).ok()?;
        let size = u32_le(&chunk[4..8]);
        match &chunk[0..4] {
            b"fmt " => {
                let fmt = read_n::<16>(r).ok()?;
                byte_rate = u32_le(&fmt[8..12]);
                r.seek(SeekFrom::Current(i64::from(size) - 16 + i64::from(size & 1))).ok()?;
            }
            b"data" => return (byte_rate > 0).then(|| f64::from(size) / f64::from(byte_rate)),
            _ => {
                r.seek(SeekFrom::Current(i64::from(size) + i64::from(size & 1))).ok()?;
            }
        }
    }
    None
}

/// Total samples over the sample rate, from STREAMINFO (the first metadata block).
fn flac(r: &mut impl Read) -> Option<f64> {
    let head = read_n::<8>(r).ok()?;
    if &head[0..4] != b"fLaC" || head[4] & 0x7F != 0 {
        return None;
    }
    let b = read_n::<18>(r).ok()?;
    let rate = (u32::from(b[10]) << 12) | (u32::from(b[11]) << 4) | (u32::from(b[12]) >> 4);
    let samples = (u64::from(b[13] & 0x0F) << 32) | u64::from(u32_be(&b[14..18]));
    (rate > 0).then(|| samples as f64 / f64::from(rate))
}

/// MP3: past the ID3v2 tag, the first frame's header; a Xing / Info frame count, else the constant bit rate.
fn mp3(r: &mut (impl Read + Seek)) -> Option<f64> {
    let len = r.seek(SeekFrom::End(0)).ok()?;
    r.seek(SeekFrom::Start(0)).ok()?;
    let mut start = 0u64;
    let id3 = read_n::<10>(r).ok()?;
    if &id3[0..3] == b"ID3" {
        let size = id3[6..10].iter().fold(0u64, |acc, &b| (acc << 7) | u64::from(b & 0x7F));
        start = 10 + size;
    }
    r.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = vec![0u8; 4096];
    let n = r.read(&mut buf).ok()?;
    let at = (0..n.saturating_sub(4)).find(|&i| buf[i] == 0xFF && buf[i + 1] & 0xE0 == 0xE0)?;
    let h = &buf[at..];
    let version = (h[1] >> 3) & 3; // 3 = MPEG 1, 2 = MPEG 2, 0 = MPEG 2.5
    if (h[1] >> 1) & 3 != 1 {
        return None; // not Layer III
    }
    const RATES1: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const RATES2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let bitrate = *if version == 3 { &RATES1 } else { &RATES2 }.get(usize::from(h[2] >> 4))?;
    let base = *[44100u32, 48000, 32000].get(usize::from((h[2] >> 2) & 3))?;
    let rate = match version {
        3 => base,
        2 => base / 2,
        0 => base / 4,
        _ => return None,
    };
    let samples = if version == 3 { 1152.0 } else { 576.0 };
    let mono = h[3] >> 6 == 3;
    let side = match (version == 3, mono) {
        (true, false) => 32,
        (true, true) | (false, false) => 17,
        (false, true) => 9,
    };
    let tag = at + 4 + side;
    if n >= tag + 12 && (&buf[tag..tag + 4] == b"Xing" || &buf[tag..tag + 4] == b"Info") && buf[tag + 7] & 1 == 1 {
        let frames = u32_be(&buf[tag + 8..tag + 12]);
        return Some(f64::from(frames) * samples / f64::from(rate));
    }
    (bitrate > 0).then(|| (len - start - at as u64) as f64 * 8.0 / (f64::from(bitrate) * 1000.0))
}
