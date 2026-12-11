//! The video area of a system without any video decoder: it offers none and every call fails with
//! [`VideoError::NoDecoder`], so the video folder view shows thumbnails only.

use crate::areas::Videos;
use crate::video::{
    FrameSize, StillCount, Storyboard, VideoDecoder, VideoError, VideoFacts, VideoPosition, VideoStream,
};
use filemar_fs::path::LocalPath;

pub(crate) struct NoVideos;

impl Videos for NoVideos {
    fn decoders(&self) -> Vec<VideoDecoder> {
        Vec::new()
    }

    fn facts(&self, _: VideoDecoder, _: &LocalPath) -> Result<VideoFacts, VideoError> {
        Err(VideoError::NoDecoder)
    }

    fn storyboard(
        &self,
        _: VideoDecoder,
        _: &LocalPath,
        _: &VideoFacts,
        _: FrameSize,
        _: StillCount,
    ) -> Result<Storyboard, VideoError> {
        Err(VideoError::NoDecoder)
    }

    fn play(
        &self,
        _: VideoDecoder,
        _: &LocalPath,
        _: FrameSize,
        _: VideoPosition,
    ) -> Result<Box<dyn VideoStream>, VideoError> {
        Err(VideoError::NoDecoder)
    }
}
