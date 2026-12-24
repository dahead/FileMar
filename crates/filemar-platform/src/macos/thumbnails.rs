//! Thumbnails from Quick Look, as the Finder shows them: pictures, videos, documents and whatever installed programs
//! add. The system keeps them in a cache of its own.

use super::{file_url, pixels};
use crate::types::Image;
use block2::RcBlock;
use objc2::AnyThread as _;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::CGSize;
use objc2_foundation::NSError;
use objc2_quick_look_thumbnailing::{
    QLThumbnailGenerationRequest, QLThumbnailGenerationRequestRepresentationTypes, QLThumbnailGenerator,
    QLThumbnailRepresentation,
};
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Duration;

/// How long a worker waits for one thumbnail: a broken or huge file must not hold it for good.
const LIMIT: Duration = Duration::from_secs(10);

/// The thumbnail of `path` at up to `size` px; `None` when Quick Look has none for it.
pub(super) fn thumbnail(path: &Path, size: u32) -> Option<Image> {
    autoreleasepool(|_| {
        let url = file_url::of(path).ok()?;
        let side = f64::from(size);
        // SAFETY: the URL names a file, and the size is in pixels at the scale 1.
        let request = unsafe {
            QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
                QLThumbnailGenerationRequest::alloc(),
                &url,
                CGSize::new(side, side),
                1.0,
                QLThumbnailGenerationRequestRepresentationTypes::Thumbnail,
            )
        };
        let (tx, rx) = channel();
        let done = RcBlock::new(move |made: *mut QLThumbnailRepresentation, _: *mut NSError| {
            // SAFETY: Quick Look passes a representation that lives as long as this call, or null with an error.
            let image = unsafe { made.as_ref() }.and_then(|made| pixels::image(&*unsafe { made.CGImage() }, size));
            // Nobody waits any more after the limit.
            let _ = tx.send(image);
        });
        // SAFETY: the block owns what it uses, so it may run on Quick Look's thread, and it is copied for it.
        unsafe {
            let generator = QLThumbnailGenerator::sharedGenerator();
            generator.generateBestRepresentationForRequest_completionHandler(&request, &done);
            match rx.recv_timeout(LIMIT) {
                Ok(image) => image,
                Err(_) => {
                    generator.cancelRequest(&request);
                    None
                }
            }
        }
    })
}
