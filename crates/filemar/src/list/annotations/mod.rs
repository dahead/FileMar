//! What the list knows about its items beside the listing, each part owning the stamp its data was made for and
//! answering itself whether it is outdated: the facts read per item on workers (`ItemFacts`: calculated folder sizes,
//! media dimensions and durations), the clipboard's cut items (`CutMarks`), the marks of "Compare the two lists"
//! (`CompareMarks`), the result a compare view shows with its checksums (`ComparedView`), and what the place and the
//! network say about the items (`PlaceItems`: unreachable network drives, whether the folder lies in a cloud folder
//! with sync attributes), where the items lie (`ItemSource`: in the place, or the trash's entries, This PC's drives,
//! the real paths of a tag view's or a compare view's items, read with them), the items' tags with their sets of
//! tag bits (`TagSets`), the last totals of the selection and the compare marks (`Summaries`), the favorites the items are told from
//! (`FavoriteMarks`), the
//! folder colors and place icons of the subfolders (`FolderColors`). [`Annotations`] holds the parts, brings them up to
//! date at the start of each paint ([`SyncInputs`]) and routes the changes that concern several of them (a read
//! replaced the items, the memory budget dropped them); the list's operations that need other parts as well (the shown
//! items, the painted rows, the item paths, a new sort, the selection) are in this module's submodules.

mod colors;
mod compare;
mod compare_marks;
mod compare_view;
mod compared;
mod cut;
mod facts;
mod favorite_marks;
mod folder_colors;
mod folder_sizes;
mod item_source;
pub(in crate::list) mod media;
mod notes;
mod places;
mod state;
mod summaries;
mod summary;
mod sync;
mod tag_sets;
mod tags;
mod unreachable;

pub(crate) use compare_marks::{CompareShow, filter_mark_label};
pub(crate) use compare_view::CompareSelection;
pub(in crate::list) use compare_view::preset;
pub(crate) use filemar_view::marks::mark_color;
pub(in crate::list) use folder_sizes::FolderSize;
pub(in crate::list) use item_source::SourceItem;
pub(in crate::list) use notes::AnnotationMsg;
pub(crate) use notes::ReadNote;
pub(in crate::list) use state::{Annotations, Stashed};
pub(crate) use summary::SelectionSummary;
pub(in crate::list) use sync::SyncInputs;
pub(in crate::list) use tag_sets::{TagRead, TagSets};
pub(crate) use tags::TagCheck;
