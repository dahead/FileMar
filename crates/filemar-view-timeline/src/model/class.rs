//! The class a segment is stacked by: folders at the bottom of a tower, then the files by their class.

use filemar_fs::tree::FileClass;

/// What a segment is, in the order the segments of a tower are stacked from the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum StackClass {
    Folder,
    File(FileClass),
}

impl StackClass {
    /// Whether the segment shows a picture where there is room: an image or a video.
    pub(crate) fn is_picture(self) -> bool {
        match self {
            StackClass::File(FileClass::Image | FileClass::Video) => true,
            StackClass::Folder
            | StackClass::File(
                FileClass::Code
                | FileClass::Document
                | FileClass::Audio
                | FileClass::Archive
                | FileClass::Binary
                | FileClass::Other,
            ) => false,
        }
    }
}
