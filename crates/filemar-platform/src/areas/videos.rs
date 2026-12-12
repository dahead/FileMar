use crate::video::{
    FrameSize, StillCount, Storyboard, VideoDecoder, VideoError, VideoFacts, VideoPosition, VideoStream,
};
use filemar_fs::cache_folder::CacheFolder;
use filemar_fs::path::LocalPath;

/// Decoding videos for the video folder view ([`crate::Platform::videos`]): facts, the stills of the hover preview
/// and playback without sound. Blocking: call them from workers. Every call names the decoder to use and fails
/// with [`VideoError::NoDecoder`] when this system does not have it.
pub trait Videos: Send + Sync {
    /// The stills of videos kept on disk (`None`: this system keeps none).
    fn storyboard_cache(&self) -> Option<CacheFolder>;
    /// The decoders this system has right now, the preferred one first; empty when it has none. May look for
    /// programs on the disk.
    fn decoders(&self) -> Vec<VideoDecoder>;
    /// Length and picture size of the video at `path`.
    fn facts(&self, decoder: VideoDecoder, path: &LocalPath) -> Result<VideoFacts, VideoError>;
    /// `stills` pictures of the video at `path`, spread evenly over its length (`facts` are this video's), each
    /// scaled to `still`.
    fn storyboard(
        &self,
        decoder: VideoDecoder,
        path: &LocalPath,
        facts: &VideoFacts,
        still: FrameSize,
        stills: StillCount,
    ) -> Result<Storyboard, VideoError>;
    /// Plays the video at `path` from `from` on, its frames scaled to `size`.
    fn play(
        &self,
        decoder: VideoDecoder,
        path: &LocalPath,
        size: FrameSize,
        from: VideoPosition,
    ) -> Result<Box<dyn VideoStream>, VideoError>;
}
