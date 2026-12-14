//! What a view may read of the list beyond its core ([`ListFacts`], a port): where items lie, their names and marks,
//! and, as one value ([`ListStatus`]), the search box's filter, the read's state and messages. The list implements it
//! (`ListInfo` borrows the parts it reads for one call); a view reads it through its [`super::view_cx::ViewCx`] only.

use super::core::{BuiltStamp, ListCore};
use super::rows::RowFacts;
use super::view_host::{ItemAt, LocalItem};
use filemar_core::folder_colors::Rgb;
use filemar_core::view_sections::ViewSections;
use filemar_fs::compare::CompareMark;
use filemar_fs::listing::{DuplicateGroup, FileItem, ItemIx, ItemVec};
use filemar_fs::path::{ItemLocation, Place};
use filemar_fs::tags::TagSet;
use filemar_platform::{DiskSpace, PlaceIcon};
use filemar_ui_base::geom::Rect;
use filemar_ui_base::text::Painter;
use gpui::Rgba;

/// The list's facts beside the core, read-only; `core` is the core of the same list. The rows' cells read theirs
/// through [`RowFacts`].
pub trait ListFacts: RowFacts {
    /// The name shown for `item`: a drive's label in This PC, else its name.
    fn display_name<'c>(&'c self, core: &'c ListCore, item: ItemIx) -> &'c str;

    /// Where item `i` lies as the source of a file operation: on this computer, on a server or inside an archive
    /// (search hits in subfolders, the items of the trash and of tag and compare views elsewhere); `None` in a place
    /// whose items lie nowhere.
    fn item_location(&self, core: &ListCore, i: ItemIx) -> Option<ItemLocation>;

    /// The place the items lie at or below: the folder a search looks in while its hits are shown, else the shown
    /// place.
    fn items_root<'c>(&'c self, core: &'c ListCore) -> Option<&'c Place>;

    /// The place item `i` opens as when it is entered, for an item that is a folder or an archive file (told from a
    /// real folder named like one by what the folder readers learned); `None` in a place without subfolders.
    fn item_place(&self, core: &ListCore, i: ItemIx) -> Option<Place>;

    /// Item `i` as a file on this computer, for its own icon or thumbnail; `None` on a server, inside an archive and
    /// in This PC.
    fn local_item<'c>(&'c self, core: &'c ListCore, i: ItemIx) -> Option<LocalItem<'c>>;

    /// Where item `i` lies, without building its path (for the icon cache).
    fn item_at<'c>(&'c self, core: &'c ListCore, i: ItemIx) -> ItemAt<'c>;

    /// The place an item is (drive, user folder), which picks its icon.
    fn place(&self, core: &ListCore, item: ItemIx) -> Option<PlaceIcon>;

    /// A network drive of This PC that does not answer.
    fn is_unreachable(&self, item: ItemIx) -> bool;

    /// Opacity of an item: hidden, cut, unreachable and (while comparing) unchanged items are faded.
    fn fade(&self, core: &ListCore, item: ItemIx, it: &FileItem) -> f32;

    fn is_cut(&self, item: ItemIx) -> bool;

    /// The compare marks, while their item indices still mean the shown items.
    fn compare_marks(&self, core: &ListCore) -> Option<&ItemVec<CompareMark>>;

    fn folder_color(&self, core: &ListCore, item: ItemIx) -> Option<Rgb>;

    /// Whether `item` is one of the user's favorites.
    fn is_favorite(&self, core: &ListCore, item: ItemIx) -> bool;

    /// The tags of `item` read so far.
    fn tag_set(&self, item: ItemIx) -> TagSet;

    /// Per item: its duplicate group (`None`: a unique file).
    fn duplicate_marks(&self, core: &ListCore) -> ItemVec<Option<DuplicateGroup>>;

    /// Whether the size of folder `item` was calculated.
    fn folder_size_known(&self, item: ItemIx) -> bool;

    /// The items are being read, or will be when the list is shown; a running saved search counts too.
    fn is_loading(&self, core: &ListCore) -> bool;

    /// What a view built once from the items stands for (the index stamp and a running search's growth).
    fn built_stamp(&self, core: &ListCore) -> BuiltStamp;

    /// What the list is busy with and shows besides its items ([`ListStatus`]).
    fn status(&self) -> ListStatus<'_>;

    /// Paints why the list shows nothing (empty folder, no search results, an error) at the top of `clip`.
    fn empty_message(&self, core: &ListCore, painter: &mut Painter, clip: Rect);
}

/// What the list is busy with and shows besides its items, read at once: values that need nothing of the core.
#[derive(Clone, Copy)]
pub struct ListStatus<'a> {
    /// Search results are shown instead of the folder's items.
    pub in_search: bool,
    /// The search box filters the shown items (its text in the folder scope, or a quick filter).
    pub filtered: bool,
    /// The folder could not be read.
    pub read_failed: bool,
    /// The status bar's message, if it is an error (the first-person and platformer views show it in their HUD).
    pub error_message: Option<&'a str>,
    /// Space on the shown folder's drive, if known.
    pub disk: Option<DiskSpace>,
    /// What type-ahead collected while it is being typed.
    pub type_ahead: Option<&'a str>,
    /// What the views' search marks look for: what type-ahead collects while it is typed, else the filter's text.
    pub find_query: Option<FindQuery<&'a str>>,
    /// Number of folders whose size is known.
    pub sized_folders: usize,
    /// The views' sections of the list's look (`ViewLook`): a view reads its own with its `Section`.
    pub look: &'a ViewSections,
    /// The colors of the tags with a bit, by bit.
    pub tag_colors: &'a [Rgba],
}

/// What the views' search marks look for, as lowercase text (`T`: borrowed from the list, or kept by a view to tell
/// what its marks were found for).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindQuery<T> {
    /// What type-ahead collects while it is typed: names starting with it match.
    TypeAhead(T),
    /// The filter's text: names containing it, or matching its wildcards, match; several patterns are separated by
    /// `;`.
    Filter(T),
}

impl<'a> FindQuery<&'a str> {
    /// Whether a lowercase name matches, as a test to run over many names.
    pub fn matcher(self) -> impl Fn(&str) -> bool + 'a {
        let filter = match self {
            FindQuery::TypeAhead(_) => None,
            FindQuery::Filter(text) => filemar_fs::listing::NamePatterns::new(text),
        };
        move |lower: &str| match self {
            FindQuery::TypeAhead(text) => lower.starts_with(text),
            FindQuery::Filter(_) => filter.as_ref().is_some_and(|f| f.matches(lower)),
        }
    }

    /// A copy a view keeps.
    pub fn to_owned(self) -> FindQuery<String> {
        match self {
            FindQuery::TypeAhead(text) => FindQuery::TypeAhead(text.to_owned()),
            FindQuery::Filter(text) => FindQuery::Filter(text.to_owned()),
        }
    }
}

impl FindQuery<String> {
    pub fn as_ref(&self) -> FindQuery<&str> {
        match self {
            FindQuery::TypeAhead(text) => FindQuery::TypeAhead(text),
            FindQuery::Filter(text) => FindQuery::Filter(text),
        }
    }
}
