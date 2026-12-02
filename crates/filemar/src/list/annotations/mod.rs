//! What the list knows about its items beside the listing, each part owning the stamp its data was made for and
//! answering itself whether it is outdated: the facts read per item on workers (`ItemFacts`: calculated folder
//! sizes, media dimensions and durations), the clipboard's cut items (`CutMarks`), the marks of "Compare the two
//! lists" (`CompareMarks`), the result a compare view shows with its checksums (`ComparedView`), and what the place
//! and the network say about the items (`PlaceItems`: the drives' labels in This PC, unreachable network drives,
//! whether the folder lies in a cloud folder with sync attributes), and the items' facts of the virtual places read with
//! them (`VirtualItems`: the trash's entries, the real paths of a tag view's or a compare view's items), the items'
//! tags as masks by tag list position (`TagMasks`), the last totals of the selection and the compare marks
//! (`Summaries`), the folder colors and place icons of the subfolders (`FolderColors`).
//! [`Annotations`] holds the parts, brings them up to date at the start of each paint (`sync.rs`, [`SyncInputs`]) and routes the changes that concern several of them (a read replaced the items, the memory budget
//! dropped them); the list's operations that need other parts as well (the shown items, the painted rows, the item
//! paths, a new sort, the selection) are in `folder_sizes.rs`, `media.rs`, `cut.rs`, `compare.rs`,
//! `compare_view.rs`, `tags.rs`, `summary.rs`
//! and `colors.rs`.

mod colors;
mod compare;
mod compare_marks;
mod compare_view;
mod compared;
mod cut;
mod facts;
mod folder_colors;
mod folder_sizes;
pub(in crate::list) mod media;
mod places;
mod state;
mod summaries;
mod summary;
mod sync;
mod tag_masks;
mod tags;
mod unreachable;
mod virtual_items;

pub(crate) use compare_marks::{CompareShow, FILTER_MARKS};
pub(in crate::list) use compare_view::preset;
pub(in crate::list) use compared::ComparedView;
pub(crate) use filemar_view::marks::mark_color;
pub(in crate::list) use folder_sizes::FolderSize;
pub(in crate::list) use state::Annotations;
pub(crate) use summary::SelectionSummary;
pub(in crate::list) use sync::SyncInputs;
pub(in crate::list) use tag_masks::TagRead;
