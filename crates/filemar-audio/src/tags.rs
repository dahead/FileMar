//! What a track's file says about it ([`TrackRead`], read by [`read_track`] with lofty, the same on every
//! system): its tags ([`TrackTags`]: title, artist, album), its length from the file's headers, and the cover
//! picture kept in the file ([`CoverArt`], still encoded as the file holds it). Blocking: worker threads only.

use crate::AudioError;
use filemar_fs::path::LocalPath;
use lofty::error::FileParseError;
use lofty::file::{AudioFile as _, TaggedFileExt as _};
use lofty::picture::PictureType;
use lofty::tag::Accessor as _;
use std::borrow::Cow;
use std::error::Error;
use std::time::Duration;

/// A track's tags and length; what the file does not say is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub length: Option<Duration>,
}

/// A picture as a file holds it: the bytes of a JPEG, PNG or another picture file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverArt(Vec<u8>);

impl CoverArt {
    /// The bytes of a picture file.
    pub fn encoded(bytes: Vec<u8>) -> CoverArt {
        CoverArt(bytes)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// What was read of a track's file.
#[derive(Clone, Debug, Default)]
pub struct TrackRead {
    pub tags: TrackTags,
    /// The front cover kept in the file, else the first picture in it.
    pub cover: Option<CoverArt>,
}

/// Reads the tags, the length and the cover picture of the track at `path`.
pub fn read_track(path: &LocalPath) -> Result<TrackRead, AudioError> {
    let file = lofty::read_from_path(path.as_path()).map_err(read_error)?;
    let length = Some(file.properties().duration()).filter(|length| !length.is_zero());
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Ok(TrackRead { tags: TrackTags { length, ..TrackTags::default() }, cover: None });
    };
    let pictures = tag.pictures();
    let cover = pictures.iter().find(|picture| picture.pic_type() == PictureType::CoverFront).or(pictures.first());
    Ok(TrackRead {
        tags: TrackTags { title: said(tag.title()), artist: said(tag.artist()), album: said(tag.album()), length },
        cover: cover.map(|picture| CoverArt(picture.data().to_vec())),
    })
}

/// Why a file could not be read: the system's error where one is behind it, else the file is no sound lofty
/// reads.
fn read_error(error: FileParseError) -> AudioError {
    let mut cause: Option<&(dyn Error + 'static)> = Some(&error);
    while let Some(error) = cause {
        if let Some(io) = error.downcast_ref::<std::io::Error>() {
            return AudioError::Io(io.to_string());
        }
        cause = error.source();
    }
    AudioError::Unsupported
}

/// A tag's text, if it says anything.
fn said(text: Option<Cow<'_, str>>) -> Option<String> {
    text.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty())
}
