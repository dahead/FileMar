//! The search box at the right end of the navigation bar (like Explorer's), the filter field of the command bar and
//! the quick filter chips beside it: the window-level state and what the parts share. The box has three scopes:
//! filter this folder (per keystroke), search subfolders by name and search file contents (both start shortly after
//! typing stops, or at once with Enter); the filter field always filters this folder. Esc clears them. The elements
//! are drawn by the window (`app/find_box.rs`, `app/filter_field.rs`, `app/chips.rs`); the list side (filtering,
//! searching) is `list/filtering.rs` and `list/search.rs`.

pub mod chips;

use crate::anim::Anim;
use crate::commands::Cmd;
use crate::list::{FileList, Scope};
use crate::widgets::TextInput;
use crate::widgets::pen;
use filemar_core::i18n::t;
use filemar_core::tr_mark;
use gpui::{Entity, Hsla, IntoElement, Subscription};

/// Window-level state of the search UI.
pub struct FindUi {
    /// The search box's text field (one per window, it edits the active tab's list).
    pub input: Entity<TextInput>,
    pub _subscription: Subscription,
    /// The scope whose placeholder the field shows.
    pub placeholder_scope: Option<Scope>,
    /// The field shows the placeholder of a saved search's view (it filters the results).
    pub saved: bool,
    /// The command bar's filter field (it filters the active tab's list in the scope "This folder").
    pub filter: Entity<TextInput>,
    pub _filter_subscription: Subscription,
    /// The pointer is over the open filter with its chips (it stays while it is used).
    pub bar_hovered: bool,
    /// How far the filter with its chips is open (0 a button … 1 field and chips), animated; without the command bar
    /// the height share of the chips bar.
    pub bar: Anim,
}

impl FindUi {
    /// Whether the filter with its chips is open for `list` (`box_focused`: the search box or the filter field has
    /// the keyboard; `menu_open`: a popup menu is open, a chip's menu keeps it).
    pub fn wants_bar(&self, list: &FileList, box_focused: bool, menu_open: bool) -> bool {
        list.find().is_active()
            || list.search_scope().is_some()
            || box_focused
            || self.bar_hovered
            || (menu_open && self.bar.target() > 0.0)
    }
}

pub fn placeholder(scope: Scope) -> &'static str {
    match scope {
        Scope::Folder => t("find.filter_placeholder"),
        Scope::Subfolders => t("common.search_subfolders"),
        Scope::Contents => t("common.search_file_contents"),
    }
}

pub fn scope_command(scope: Scope) -> Cmd {
    match scope {
        Scope::Folder => Cmd::Filter,
        Scope::Subfolders => Cmd::SearchSubfolders,
        Scope::Contents => Cmd::SearchContents,
    }
}

/// The scope a search command focuses (`None`: not a search command).
pub fn command_scope(cmd: Cmd) -> Option<Scope> {
    match cmd {
        Cmd::Filter => Some(Scope::Folder),
        Cmd::SearchSubfolders => Some(Scope::Subfolders),
        Cmd::SearchContents => Some(Scope::Contents),
        _ => None,
    }
}

/// The magnifier of the scope button (14 × 14).
pub fn magnifier(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(14.0, color, |p| {
        p.width = 1.4;
        p.circle(-1.5, -1.5, 4.5);
        p.line((1.8, 1.8), (5.5, 5.5));
    })
}

/// The subfolders button: a folder with two subfolders hanging from it (14 × 14).
pub fn subfolders(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(14.0, color, |p| {
        p.width = 1.2;
        p.rect(-2.5, -4.0, 7.0, 4.0);
        p.polyline(&[(-4.5, -2.0), (-4.5, 4.5), (-1.5, 4.5)]);
        p.line((-4.5, 1.0), (-1.5, 1.0));
        p.rect(1.5, 1.0, 5.0, 2.5);
        p.rect(1.5, 4.5, 5.0, 2.5);
    })
}

/// A small "⌄" (10 × 10).
pub fn chevron(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(10.0, color, |p| {
        p.width = 1.2;
        p.polyline(&[(-3.0, -1.5), (0.0, 1.5), (3.0, -1.5)]);
    })
}

/// The "×" of the clear and remove buttons (12 × 12).
pub fn cross(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(12.0, color, |p| {
        let s = 4.0;
        p.line((-s, -s), (s, s));
        p.line((-s, s), (s, -s));
    })
}

/// "Searching subfolders … 120 found", "120 found in 0.8 s", "12 of 340 items": the summary right of the chips.
pub fn summary(list: &FileList, out: &mut String) {
    use crate::list::format::{decimal, thousands};
    out.clear();
    let shown = list.shown_count();
    match list.search_scope() {
        Some(scope) => {
            if list.is_search_running() {
                out.push_str(t(if scope == Scope::Contents {
                    tr_mark!("find.searching_file_contents")
                } else {
                    tr_mark!("find.searching")
                }));
            }
            let mut number = String::new();
            thousands(shown as u64, &mut number);
            out.push_str(&filemar_core::tn!("find.results", shown, number));
            // Where the running search is, so it is plain that it goes on.
            if let Some(location) = list.search_location() {
                out.push_str(" · ");
                out.push_str(&location);
            }
            if let Some(elapsed) = list.search_elapsed() {
                let mut secs = String::new();
                decimal(elapsed.as_secs_f64(), 1, &mut secs);
                out.push_str(&filemar_core::tf!("find.in_seconds", secs));
            }
        }
        // The FSN view keeps every item and counts the matches in the whole scanned tree.
        None if let Some(found) = list.fsn_found() => {
            let mut number = String::new();
            thousands(found as u64, &mut number);
            out.push_str(&filemar_core::tn!("find.results", found, number));
        }
        None if list.find().is_active() => {
            let (mut shown_text, mut total) = (String::new(), String::new());
            thousands(shown as u64, &mut shown_text);
            thousands(list.unfiltered_count() as u64, &mut total);
            out.push_str(&filemar_core::tf!("find.shown_of_items", shown_text, total));
        }
        None => {}
    }
}
