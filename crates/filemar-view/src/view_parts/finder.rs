//! The list panel of the game views (fps, plat): type part of a name and the matching items of the shown folder are
//! listed (`Source::Items`), or the favorite and recent folders (`Source::Places`); Up/Down, Page Up/Down and the wheel
//! move through the hits, Enter or a click chooses one. The view owns what choosing does and the panel's frame.

use crate::core::{IndexStamp, ListCore};
use crate::view_cx::ViewRead;
use crate::view_host::ViewHost;
use filemar_core::keys::Key;
use filemar_core::navigation::FavoriteTarget;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::place_label::PlaceLabel;
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_ui_base::theme::mix;
use gpui::{Keystroke, Rgba};
use std::borrow::Cow;

/// What the panel lists.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The shown folder's items whose name holds the query.
    Items,
    /// The favorite and recent folders whose path holds the query.
    Places,
}

/// A hit; an item's index means what it meant at the last fill.
pub enum Found {
    Item(ItemIx),
    Place(Place),
}

/// What choosing a row of the panel finds ([`Finder::hit`]).
pub enum FinderHit {
    /// The panel has no such row.
    NoRow,
    /// The row's item was removed meanwhile.
    Gone,
    Found(Found),
}

/// The colors the panel's texts are painted in.
#[derive(Clone, Copy)]
pub struct FinderInk {
    pub text: Rgba,
    /// The hint in the empty query, a hit's detail and "no matches".
    pub dim: Rgba,
}

/// The panel's own texts (the view's).
#[derive(Clone, Copy)]
pub struct FinderTexts<'a> {
    /// Shown in place of the query while it is empty.
    pub type_to_filter: &'a str,
    /// Shown without hits.
    pub no_matches: &'a str,
}

/// A row painted by the panel: where it is on screen and its number among the hits.
#[derive(Clone, Copy)]
pub struct FinderRow {
    pub rect: Rect,
    pub row: usize,
}

/// The look of the panel's rows (the view's theme).
pub struct FinderStyle {
    /// Height of a row.
    pub row: f32,
    /// Rows shown at once (a page).
    pub rows: usize,
    /// Most items listed.
    pub max: usize,
    pub radius: f32,
    /// Mixed with the accent for the cursor's row.
    pub solid: Rgba,
}

/// What a key did in the panel ([`Finder::key`]).
pub enum FinderKey {
    /// Esc: the panel closes.
    Close,
    /// Enter: the cursor's hit is chosen.
    Choose,
    /// The cursor moved or the query changed (the hits are filled again).
    Changed,
    /// A key that types nothing: left alone.
    Ignored,
}

pub struct Finder {
    source: Source,
    query: String,
    hits: Vec<Found>,
    stamp: IndexStamp,
    cursor: usize,
    top: usize,
}

impl Finder {
    pub fn new(source: Source) -> Self {
        Finder { source, query: String::new(), hits: Vec::new(), stamp: IndexStamp::default(), cursor: 0, top: 0 }
    }

    pub fn source(&self) -> Source {
        self.source
    }

    /// Lets the item hits go once item indices mean other items (a refresh, another folder).
    pub fn drop_stale(&mut self, core: &ListCore) {
        if !core.content().accepts(self.stamp) {
            self.stamp = core.content().index_stamp();
            self.hits.retain(|h| matches!(h, Found::Place(_)));
            (self.cursor, self.top) = (0, 0);
        }
        // In range while the stamp fits; skipped rather than painted should that ever break.
        self.hits.retain(|h| !matches!(h, Found::Item(i) if !core.listing().contains(*i)));
    }

    /// Fills the hits for the query, the cursor on the first.
    pub fn fill(&mut self, vcx: &ViewRead<'_>, style: &FinderStyle, cx: &gpui::App) {
        let core = vcx.core;
        let q = self.query.to_lowercase();
        self.hits.clear();
        (self.cursor, self.top, self.stamp) = (0, 0, core.content().index_stamp());
        match self.source {
            Source::Items => {
                for &i in core.shown().view() {
                    if self.hits.len() >= style.max {
                        break;
                    }
                    if q.is_empty() || core.listing().lower(i).contains(&q) {
                        self.hits.push(Found::Item(i));
                    }
                }
            }
            Source::Places => {
                let host = vcx.host();
                let favorites = host.settings(cx).navigation.favorites.iter().filter_map(|x| match x.target() {
                    FavoriteTarget::Folder(place) => Some(place),
                    FavoriteTarget::File(_) => None,
                });
                let recent = host.session(cx).recent_folders.iter();
                for place in favorites.chain(recent) {
                    let known = self.hits.iter().any(|h| matches!(h, Found::Place(x) if x == place));
                    if !known && (q.is_empty() || place.to_string().to_lowercase().contains(&q)) {
                        self.hits.push(Found::Place(place.clone()));
                    }
                }
            }
        }
    }

    /// A key while the panel is open (without Ctrl or Alt): moves the cursor, or types into the query and fills
    /// the hits again.
    pub fn key(&mut self, ks: &Keystroke, vcx: &ViewRead<'_>, style: &FinderStyle, cx: &gpui::App) -> FinderKey {
        let n = self.hits.len();
        match Key::of(ks) {
            Some(Key::Escape) => return FinderKey::Close,
            Some(Key::Enter) => return FinderKey::Choose,
            Some(Key::ArrowUp) => self.cursor = self.cursor.saturating_sub(1),
            Some(Key::ArrowDown) => self.cursor = (self.cursor + 1).min(n.saturating_sub(1)),
            Some(Key::PageUp) => self.cursor = self.cursor.saturating_sub(style.rows),
            Some(Key::PageDown) => self.cursor = (self.cursor + style.rows).min(n.saturating_sub(1)),
            Some(Key::Backspace) => {
                self.query.pop();
                self.fill(vcx, style, cx);
            }
            _ => {
                let Some(text) = ks.key_char.as_deref().filter(|t| !t.chars().any(char::is_control)) else {
                    return FinderKey::Ignored;
                };
                self.query.push_str(text);
                self.fill(vcx, style, cx);
            }
        }
        self.keep_cursor_shown(style);
        FinderKey::Changed
    }

    /// The first row shown follows the cursor.
    pub fn keep_cursor_shown(&mut self, style: &FinderStyle) {
        if self.cursor < self.top {
            self.top = self.cursor;
        } else if self.cursor >= self.top + style.rows {
            self.top = self.cursor + 1 - style.rows;
        }
    }

    /// The wheel moves the rows shown by `lines`.
    pub fn scroll(&mut self, lines: f32, style: &FinderStyle) {
        let max = self.hits.len().saturating_sub(style.rows);
        let step = (-lines).round() as isize;
        self.top = (self.top as isize + step).clamp(0, max as isize) as usize;
    }

    /// The hit of row `row` (`None`: the cursor's), an item as it is now.
    pub fn hit(&mut self, core: &ListCore, row: Option<usize>) -> FinderHit {
        self.drop_stale(core);
        match self.hits.get(row.unwrap_or(self.cursor)) {
            None => FinderHit::NoRow,
            Some(Found::Item(i)) => match core.content().resolve(self.stamp.at(*i)) {
                Some(i) => FinderHit::Found(Found::Item(i)),
                None => FinderHit::Gone,
            },
            Some(Found::Place(p)) => FinderHit::Found(Found::Place(p.clone())),
        }
    }

    /// Paints the query and the rows shown into the panel `r`; returns the rows painted.
    pub fn paint(
        &self,
        vcx: &ViewRead<'_>,
        pt: &mut Painter,
        r: Rect,
        FinderInk { text, dim }: FinderInk,
        style: &FinderStyle,
        FinderTexts { type_to_filter, no_matches }: FinderTexts<'_>,
    ) -> Vec<FinderRow> {
        let mut y = r.top() + style.row * 1.6;
        let query = if self.query.is_empty() { type_to_filter.to_owned() } else { format!("{}▏", self.query) };
        let color = if self.query.is_empty() { dim } else { text };
        pt.text(v2(r.left() + 12.0, y), Align::Left, &query, Size::Body, color);
        y += style.row;
        let mut rows = Vec::new();
        let hover = mix(vcx.core.palette().accent, style.solid, 0.45);
        for (k, hit) in self.hits.iter().enumerate().skip(self.top).take(style.rows) {
            let row = Rect::from_min_size(v2(r.left() + 6.0, y - style.row / 2.0), v2(r.width() - 12.0, style.row));
            if k == self.cursor {
                pt.rect(row, style.radius, hover);
            }
            let (name, detail) = match hit {
                Found::Item(i) => (vcx.display_name(*i).to_owned(), String::new()),
                Found::Place(p) => {
                    let saved = &vcx.host().settings(pt.cx).search.saved_searches;
                    (p.label(saved).into_owned(), p.address(saved).into_owned())
                }
            };
            let (line, _) = pt.name_line_in(&name, Size::Body, text, row.width() * 0.45);
            pt.line(&line, row.left() + 6.0, y, Size::Body);
            if !detail.is_empty() {
                let (line, _) = pt.name_line_in(&detail, Size::Small, dim, row.width() * 0.5);
                pt.line(&line, row.right() - 6.0 - f32::from(line.width()), y, Size::Small);
            }
            rows.push(FinderRow { rect: row, row: k });
            y += style.row;
        }
        if self.hits.is_empty() {
            pt.text(v2(r.center().x, y), Align::Center, no_matches, Size::Body, dim);
        }
        rows
    }
}

/// A place's name as the panels show it (its caption: a folder's name, "This PC", a saved search's name).
pub fn place_name<'a>(place: &'a Place, host: &dyn ViewHost, cx: &gpui::App) -> Cow<'a, str> {
    place.label(&host.settings(cx).search.saved_searches)
}
