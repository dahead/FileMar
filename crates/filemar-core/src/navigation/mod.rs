//! Navigation aids the user keeps: the favorites, the tabs' back/forward history and the recent folders, and the
//! order and visibility of the navigation pane's sections. (Not `place`, which is what a path is.)

mod favorites;
mod history;
mod sidebar;

pub use favorites::{
    Favorite, FavoriteId, FavoriteList, FavoriteSlot, FavoriteTarget, Removed as RemovedFavorite, format_path_list,
    parse_path_list,
};
pub use history::{
    Heading, History, HistoryDirection, HistoryStep, Recent, RecentEntry, RecentFiles, RecentPlaces, SearchScope,
    SearchStep,
};
pub use sidebar::{SectionLayout, SidebarSection, Visibility, move_entry};
