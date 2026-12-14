//! A finished search the list left ([`LeftSearch`]): a hit was opened, the tab went elsewhere or the search box was
//! cleared. The list keeps the last one with its hits, selection and scroll position, so Back or Forward to its step
//! of the history shows it again at once instead of searching again.

use super::Results;
use crate::list::annotations::Stashed;
use filemar_core::navigation::SearchStep;
use filemar_core::settings::SortOrder;
use filemar_fs::listing::FolderPlacement;
use filemar_ui_base::geom::V2;
use filemar_view::core::Items;

/// A finished search as the list left it.
pub(in crate::list) struct LeftSearch {
    /// The search as the history names it.
    pub(in crate::list) step: SearchStep,
    pub(in crate::list) results: Results,
    /// The hits with their order and selection.
    pub(in crate::list) items: Items,
    /// The annotations' part of the hits (compare result, real paths).
    pub(in crate::list) annotations: Stashed,
    pub(in crate::list) sort: SortOrder,
    pub(in crate::list) folders: FolderPlacement,
    pub(in crate::list) scroll: V2,
}
