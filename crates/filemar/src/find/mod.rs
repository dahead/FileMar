//! The search box at the right end of the navigation bar (like Explorer's), the filter field of the command bar and
//! the quick filter chips beside it: the window-level state and what the parts share. The box has three scopes:
//! filter this folder (per keystroke), search subfolders by name and search file contents (both start shortly after
//! typing stops, or at once with Enter); the filter field always filters this folder. Esc clears them. The elements
//! are drawn by the window; the list side (filtering, searching) is the list's.

pub(crate) mod chips;

use crate::app_state::settings_store::SettingsStore;
use crate::glyphs::{self, Way};
use crate::list::{FileList, Scope, ShownList};
use crate::widgets::pen;
use crate::widgets::{InputEvent, TextInput};
use filemar_i18n::t;
use filemar_ui_base::anim::Anim;
use filemar_ui_base::theme::look::ArrowForm;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{AnyElement, App, AppContext as _, Context, Entity, Hsla, IntoElement, Rgba, Subscription, Window};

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
    /// Where the pointer is for the open filter with its chips (it stays open while the pointer is over it).
    bar_pointer: BarPointer,
    /// How far the filter with its chips is open (0 a button … 1 field and chips), animated; without the command bar
    /// the height share of the chips bar.
    bar: Anim,
}

/// Where the pointer is for the open filter with its chips.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BarPointer {
    Away,
    /// Over it: it stays open.
    Over,
    /// Over it, but the filter's button closed it: it opens again by a click or a filter, not by the pointer, until
    /// the pointer has left.
    OverClosed,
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
            let mut input = TextInput::new(window, cx).with_placeholder(Scope::Folder.placeholder());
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
            bar_pointer: BarPointer::Away,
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
                i.set_placeholder(if saved { t("find.filter_results_placeholder") } else { scope.placeholder() });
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
        self.bar_pointer = match (hovered, self.bar_pointer) {
            (false, _) => BarPointer::Away,
            (true, BarPointer::OverClosed) => BarPointer::OverClosed,
            (true, _) => BarPointer::Over,
        };
    }

    /// The filter's button closed the open filter: the pointer over it no longer keeps it open until it leaves.
    pub(crate) fn close_bar(&mut self) {
        if self.bar_pointer == BarPointer::Over {
            self.bar_pointer = BarPointer::OverClosed;
        }
    }

    /// Opens (`wanted`) or closes the filter with its chips and returns how far it is open (0 … 1, animated).
    pub(crate) fn animate_bar(&mut self, wanted: bool, window: &mut Window, cx: &mut App) -> f32 {
        let now = filemar_ui_base::anim::now();
        let duration = filemar_ui_base::anim::duration(m::MOTION_MOVE, SettingsStore::read(cx));
        self.bar.set(if wanted { 1.0 } else { 0.0 }, now, duration);
        let shown = self.bar.get(now, duration);
        if self.bar.is_moving(now, duration) {
            filemar_ui_base::anim::request_frame(window, cx);
        }
        if shown <= 0.0 {
            self.bar_pointer = BarPointer::Away;
        }
        shown
    }

    /// Whether the filter with its chips is open for `list` (`box_focused`: the search box or the filter field has
    /// the keyboard; `menu_open`: a popup menu or a command bar drop-down is open, which keeps it while it is open).
    pub(crate) fn wants_bar(&self, list: &FileList, box_focused: bool, menu_open: bool) -> bool {
        list.find().is_active()
            || list.search_scope().is_some()
            || box_focused
            || self.bar_pointer == BarPointer::Over
            || (menu_open && self.bar.target() > 0.0)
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

/// The small arrow of what opens a menu (10 × 10).
pub(crate) fn chevron(color: Rgba, p: &Palette) -> AnyElement {
    if p.look.sizes().arrows == ArrowForm::Solid {
        return glyphs::arrow(Way::Down, 10.0, color, p);
    }
    pen::icon(10.0, color, |p| {
        p.set_width(1.2);
        p.polyline(&[(-3.0, -1.5), (0.0, 1.5), (3.0, -1.5)]);
    })
    .into_any_element()
}

/// The "×" of the clear and remove buttons (12 × 12).
pub(crate) fn cross(color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(12.0, color, |p| {
        let s = 4.0;
        p.line((-s, -s), (s, s));
        p.line((-s, s), (s, -s));
    })
}

/// "12 of 340 items", "120 found": the summary right of the chips while a filter applies. A search says how far it
/// is in the status bar instead, so the chips and the buttons beside them keep their place while it runs.
pub(crate) fn summary(list: &ShownList<'_>, out: &mut String) {
    use filemar_ui_base::format::thousands;
    out.clear();
    let shown = list.shown_count();
    match list.search_scope() {
        Some(_) => {}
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
