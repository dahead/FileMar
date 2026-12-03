//! Navigation aids the user keeps: the favorites, the tabs' back/forward history and the recent folders, and the
//! order and visibility of the navigation pane's sections. (Not `place`, which is what a path is.)

mod favorites;
mod history;
mod sidebar;

pub use favorites::{
    Favorite, FavoriteId, Favorites, follow_move, format_path_list, is_hidden, parse_path_list, set_hidden,
};
pub use history::{History, HistoryDirection, RecentPlaces};
pub use sidebar::{SectionLayout, SidebarSection, move_entry};
