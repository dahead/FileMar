//! The search box at the right end of the navigation bar (like Explorer's), the filter field of the command bar and
//! the quick filter chips beside it: the window-level state and what the parts share. The box has three scopes:
//! filter this folder (per keystroke), search subfolders by name and search file contents (both start shortly after
//! typing stops, or at once with Enter); the filter field always filters this folder. Esc clears them. The elements
//! are drawn by the window (`app/find_box.rs`, `app/filter_field.rs`, `app/chips.rs`); the list side (filtering,
//! searching) is `list/filtering.rs` and `list/search.rs`.

pub(crate) mod chips;

use crate::commands::Cmd;
use crate::list::{FileList, Scope, ShownList};
use crate::shared::Shared;
use crate::widgets::pen;
use crate::widgets::{InputEvent, TextInput};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::anim::Anim;
use filemar_ui_base::theme::metrics as m;
use gpui::{App, AppContext as _, Context, Entity, Hsla, IntoElement, Subscription, Window};

/// Window-level state of the search UI.
pub(crate) struct FindUi {
    /// The search box's text field (one per window, it edits the active tab's list).
    input: Entity<TextInput>,
    _subscription: Subscription,
    /// The scope whose placeholder the field shows.
    placeholder_scope: Option<Scope>,
    /// The field shows the placeholder of a saved search's view (it filters the results).
    saved: bool,
    /// The command bar's filter field (it filters the active tab's list in the scope "This folder").
    filter: Entity<TextInput>,
    _filter_subscription: Subscription,
    /// The pointer is over the open filter with its chips (it stays while it is used).
    bar_hovered: bool,
    /// How far the filter with its chips is open (0 a button … 1 field and chips), animated; without the command bar
    /// the height share of the chips bar.
    bar: Anim,
}

/// What the window (`V`, the view that owns the search UI) does with an event of the search box or the filter
/// field.
pub(crate) type InputHandler<V> = fn(&mut V, &InputEvent, &mut Window, &mut Context<V>);

impl FindUi {
    /// The search UI's state with its two text fields (created with the window); their events go to `on_search` and
    /// `on_filter`.
    pub(crate) fn new<V: 'static>(
        window: &mut Window,
        cx: &mut Context<V>,
        on_search: InputHandler<V>,
        on_filter: InputHandler<V>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(placeholder(Scope::Folder));
            input.options_mut().forward_keys = true;
            input
        });
        let subscription =
            cx.subscribe_in(&input, window, move |root, _, e: &InputEvent, window, cx| on_search(root, e, window, cx));
        let filter = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("find.filter_placeholder"));
            input.options_mut().forward_keys = true;
            input
        });
        let filter_subscription =
            cx.subscribe_in(&filter, window, move |root, _, e: &InputEvent, window, cx| on_filter(root, e, window, cx));
        FindUi {
            input,
            _subscription: subscription,
            placeholder_scope: Some(Scope::Folder),
            saved: false,
            filter,
            _filter_subscription: filter_subscription,
            bar_hovered: false,
            bar: Anim::new(0.0),
        }
    }

    /// The search box has the keyboard.
    pub(crate) fn search_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).is_focused(window)
    }

    /// The filter field has the keyboard.
    pub(crate) fn filter_focused(&self, window: &Window, cx: &App) -> bool {
        self.filter.read(cx).is_focused(window)
    }

    /// The search box gets the keyboard.
    pub(crate) fn focus_search_box(&self, window: &mut Window, cx: &mut App) {
        TextInput::focus(&self.input, window, cx);
    }

    /// The search box gets the keyboard with its text selected.
    pub(crate) fn select_search_box(&self, window: &mut Window, cx: &mut App) {
        let input = self.input.clone();
        input.update(cx, |i, cx| i.select_all(cx));
        TextInput::focus(&input, window, cx);
    }

    /// The filter field gets the keyboard.
    pub(crate) fn focus_filter_field(&self, window: &mut Window, cx: &mut App) {
        TextInput::focus(&self.filter, window, cx);
    }

    /// The filter field gets the keyboard with its text selected.
    pub(crate) fn select_filter_field(&self, window: &mut Window, cx: &mut App) {
        let input = self.filter.clone();
        input.update(cx, |i, cx| i.select_all(cx));
        TextInput::focus(&input, window, cx);
    }

    /// The search box's text.
    pub(crate) fn search_text(&self, cx: &App) -> String {
        self.input.read(cx).text().to_owned()
    }

    /// The filter field's text.
    pub(crate) fn filter_text(&self, cx: &App) -> String {
        self.filter.read(cx).text().to_owned()
    }

    /// The search box's field showing the list's `text` with the placeholder of `scope` (`saved`: a saved search's
    /// view), to draw.
    pub(crate) fn search_box_input(
        &mut self,
        text: &str,
        scope: Scope,
        saved: bool,
        cx: &mut App,
    ) -> Entity<TextInput> {
        // The list changes its text itself too (a new folder resets it, Esc clears it).
        let input = self.input.clone();
        if input.read(cx).text() != text || self.placeholder_scope != Some(scope) || self.saved != saved {
            self.placeholder_scope = Some(scope);
            self.saved = saved;
            input.update(cx, |i, cx| {
                if i.text() != text {
                    i.set_text(text.to_owned(), cx);
                }
                // A saved search's view only filters its results.
                i.set_placeholder(if saved { t("find.filter_results_placeholder") } else { placeholder(scope) });
            });
        }
        input
    }

    /// The filter field showing `text`, to draw.
    pub(crate) fn filter_input(&self, text: &str, cx: &mut App) -> Entity<TextInput> {
        let input = self.filter.clone();
        if input.read(cx).text() != text {
            input.update(cx, |i, cx| i.set_text(text.to_owned(), cx));
        }
        input
    }

    /// Whether the filter with its chips is open or opening.
    pub(crate) fn bar_opening(&self) -> bool {
        self.bar.target() > 0.0
    }

    /// The pointer came over the open filter with its chips or left it.
    pub(crate) fn set_bar_hovered(&mut self, hovered: bool) {
        self.bar_hovered = hovered;
    }

    /// Opens (`wanted`) or closes the filter with its chips and returns how far it is open (0 … 1, animated).
    pub(crate) fn animate_bar(&mut self, wanted: bool, window: &mut Window, cx: &mut App) -> f32 {
        let now = filemar_ui_base::anim::now();
        let duration = filemar_ui_base::anim::duration(m::MOTION_MOVE, Shared::get(cx).settings());
        self.bar.set(if wanted { 1.0 } else { 0.0 }, now, duration);
        let shown = self.bar.get(now, duration);
        if self.bar.is_moving(now, duration) {
            filemar_ui_base::anim::request_frame(window, cx);
        }
        if shown <= 0.0 {
            self.bar_hovered = false;
        }
        shown
    }

    /// Whether the filter with its chips is open for `list` (`box_focused`: the search box or the filter field has
    /// the keyboard; `menu_open`: a popup menu is open, a chip's menu keeps it).
    pub(crate) fn wants_bar(&self, list: &FileList, box_focused: bool, menu_open: bool) -> bool {
        list.find().is_active()
            || list.search_scope().is_some()
            || box_focused
            || self.bar_hovered
            || (menu_open && self.bar.target() > 0.0)
    }
}

pub(crate) fn placeholder(scope: Scope) -> &'static str {
    match scope {
        Scope::Folder => t("find.filter_placeholder"),
        Scope::Subfolders => t("common.search_subfolders"),
        Scope::Contents => t("common.search_file_contents"),
    }
}

pub(crate) fn scope_command(scope: Scope) -> Cmd {
    match scope {
        Scope::Folder => Cmd::Filter,
        Scope::Subfolders => Cmd::SearchSubfolders,
        Scope::Contents => Cmd::SearchContents,
    }
}

/// The scope a search command focuses (`None`: not a search command).
pub(crate) fn command_scope(cmd: Cmd) -> Option<Scope> {
    match cmd {
        Cmd::Filter => Some(Scope::Folder),
        Cmd::SearchSubfolders => Some(Scope::Subfolders),
        Cmd::SearchContents => Some(Scope::Contents),
        _ => None,
    }
}

/// The magnifier of the scope button (14 × 14).
pub(crate) fn magnifier(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(14.0, color, |p| {
        p.set_width(1.4);
        p.circle(-1.5, -1.5, 4.5);
        p.line((1.8, 1.8), (5.5, 5.5));
    })
}

/// The subfolders button: a folder with two subfolders hanging from it (14 × 14).
pub(crate) fn subfolders(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(14.0, color, |p| {
        p.set_width(1.2);
        p.rect(-2.5, -4.0, 7.0, 4.0);
        p.polyline(&[(-4.5, -2.0), (-4.5, 4.5), (-1.5, 4.5)]);
        p.line((-4.5, 1.0), (-1.5, 1.0));
        p.rect(1.5, 1.0, 5.0, 2.5);
        p.rect(1.5, 4.5, 5.0, 2.5);
    })
}

/// A small "⌄" (10 × 10).
pub(crate) fn chevron(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(10.0, color, |p| {
        p.set_width(1.2);
        p.polyline(&[(-3.0, -1.5), (0.0, 1.5), (3.0, -1.5)]);
    })
}

/// The "×" of the clear and remove buttons (12 × 12).
pub(crate) fn cross(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(12.0, color, |p| {
        let s = 4.0;
        p.line((-s, -s), (s, s));
        p.line((-s, s), (s, -s));
    })
}

/// "Searching subfolders … 120 found", "120 found in 0.8 s", "12 of 340 items": the summary right of the chips.
pub(crate) fn summary(list: &ShownList<'_>, out: &mut String) {
    use filemar_ui_base::format::{decimal, thousands};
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
            out.push_str(&filemar_i18n::tn!("find.results", shown, number));
            // Where the running search is, so it is plain that it goes on.
            if let Some(location) = list.search_location() {
                out.push_str(" · ");
                out.push_str(&location);
            }
            if let Some(elapsed) = list.search_elapsed() {
                let mut secs = String::new();
                decimal(elapsed.as_secs_f64(), 1, &mut secs);
                out.push_str(&filemar_i18n::tf!("find.in_seconds", secs));
            }
        }
        // A view that keeps every item counts the matches itself (FSN: in the whole scanned tree).
        None if let Some(found) = list.view_filter_matches() => {
            let mut number = String::new();
            thousands(found as u64, &mut number);
            out.push_str(&filemar_i18n::tn!("find.results", found, number));
        }
        None if list.find().is_active() => {
            let (mut shown_text, mut total) = (String::new(), String::new());
            thousands(shown as u64, &mut shown_text);
            thousands(list.unfiltered_count() as u64, &mut total);
            out.push_str(&filemar_i18n::tf!("find.shown_of_items", shown_text, total));
        }
        None => {}
    }
}
