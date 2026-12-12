use crate::types::{Image, PlaceIcon};
use filemar_fs::cache_folder::CacheFolder;
use filemar_fs::listing::{Attrs, Ext, FileType, ItemKind};
use filemar_fs::path::LocalPath;
use std::path::Path;

/// Icons and thumbnails ([`crate::Platform::icons`]). Blocking: call them from workers.
pub trait Icons: Send + Sync {
    /// Icon of a file type or of a folder, about `size` px square.
    fn type_icon(&self, ty: &FileType, size: u32) -> Option<Image>;
    /// True if items of this type have their own icon (executables, shortcuts, folders with a custom icon).
    fn needs_item_icon(&self, ext: Option<&Ext>, kind: ItemKind, attrs: Attrs) -> bool;
    /// Icon of one specific item, for types where [`Icons::needs_item_icon`] is true.
    fn item_icon(&self, path: &LocalPath, size: u32) -> Option<Image>;
    /// Icon of a program given as a custom command's program: an absolute path or a name found on `PATH`
    /// (Windows: the executable's icon; Linux: the icon theme's icon of the program's name).
    fn program_icon(&self, program: &str, size: u32) -> Option<Image>;
    /// Icon of a place (drive, user folder, This PC, trash, …) at `path`, about `size` px square; `None` when the
    /// system has none (the caller draws its own glyph). Never touches a network or removable drive.
    fn place_icon(&self, place: PlaceIcon, path: &Path, size: u32) -> Option<Image>;
    /// Display name of a file type, e.g. "Text Document".
    fn type_name(&self, ty: &FileType) -> Option<String>;
    /// Thumbnail at most `size` px on the longer side; `None` if the file has no preview image.
    fn thumbnail(&self, path: &LocalPath, size: u32) -> Option<Image>;
    /// The thumbnails kept on disk, where filemar may empty them (`None`: the system keeps them itself, out of
    /// filemar's reach). Other programs may share this cache.
    fn thumbnail_cache(&self) -> Option<CacheFolder>;
}
