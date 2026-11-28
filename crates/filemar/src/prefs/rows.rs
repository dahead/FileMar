//! Building blocks of the settings pages: section headings with their cards and setting rows that know whether
//! they match the search. A setting row is Fluent style – title and help on the left, its control on the right –
//! and the rows of a card are divided by thin lines. While searching, every page is built through the same
//! [`Rows`]; page titles and section headings appear only above rows that match, so the result reads like the pages
//! themselves, just shorter. Rows collect elements; [`Rows::finish`] returns the page column.

use super::SettingsDialog;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::controls::{group_box, help_text, switch};
use crate::widgets::dropdown::{OpenMenu, choice_entries, dropdown};
use filemar_core::settings::Settings;
use gpui::{
    AnyElement, App, BorrowAppContext as _, Context, Div, FontWeight, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

/// Changes the settings, saves them and lets every window follow.
pub fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    cx.update_global::<Shared, _>(|s, cx| {
        f(&mut s.settings);
        s.save_settings(cx);
    });
    cx.refresh_windows();
}

/// A change of the settings waiting to be applied.
pub type SettingsChange = Box<dyn FnOnce(&mut Settings)>;

/// How long typing in a settings field pauses before the change is applied.
const TYPING_PAUSE: std::time::Duration = std::time::Duration::from_millis(300);

/// A change typed into a settings field: applied with [`update_settings`] once typing pauses (or the settings
/// window closes), not for every keystroke – each application saves and redraws every window.
pub fn update_settings_typed(
    d: &mut SettingsDialog,
    cx: &mut Context<SettingsDialog>,
    f: impl FnOnce(&mut Settings) + 'static,
) {
    d.typed.push(Box::new(f));
    d.typed_flush = Some(cx.spawn(async move |this, cx| {
        cx.background_executor().timer(TYPING_PAUSE).await;
        let _ = this.update(cx, |d, cx| d.flush_typed(cx));
    }));
}

impl SettingsDialog {
    /// Applies the typed changes that wait for a pause.
    pub fn flush_typed(&mut self, cx: &mut App) {
        self.typed_flush = None;
        let changes = std::mem::take(&mut self.typed);
        if !changes.is_empty() {
            update_settings(cx, |s| changes.into_iter().for_each(|f| f(s)));
        }
    }
}

pub struct Rows<'a> {
    /// Lowercase search text ("" = not searching).
    filter: &'a str,
    pub p: &'static Palette,
    /// Rows shown so far (searching: matches).
    pub shown: usize,
    pending_page: Option<&'static str>,
    pending_section: Option<&'static str>,
    /// The current section's heading matches the search: all its rows are shown.
    section_matches: bool,
    first_section: bool,
    column: Vec<AnyElement>,
    /// The finished rows of the open section card.
    card: Option<Vec<AnyElement>>,
    /// Free elements of the card's row being built by [`Rows::add`] (lists, buttons, notes).
    block: Vec<AnyElement>,
    /// The open drop-down of the settings window.
    pub menus: OpenMenu,
    /// The heading of the section to scroll to (its text), and where it landed in the page column.
    pub anchor: Option<&'static str>,
    pub anchor_ix: Option<usize>,
}

impl<'a> Rows<'a> {
    pub fn new(filter: &'a str, p: &'static Palette, menus: OpenMenu) -> Self {
        Rows {
            filter,
            p,
            shown: 0,
            pending_page: None,
            pending_section: None,
            section_matches: false,
            first_section: true,
            column: Vec::new(),
            card: None,
            block: Vec::new(),
            menus,
            anchor: None,
            anchor_ix: None,
        }
    }

    pub fn searching(&self) -> bool {
        !self.filter.is_empty()
    }

    fn matches(&self, text: &str) -> bool {
        text.to_lowercase().contains(self.filter)
    }

    /// Adds a free element to the open card's current row (or to the page when no card is open). Consecutive
    /// elements share one row; a setting row or [`Rows::end_row`] ends it.
    pub fn add(&mut self, element: impl IntoElement) {
        let element = element.into_any_element();
        if self.card.is_some() {
            self.block.push(element);
        } else {
            self.column.push(element);
        }
    }

    /// Ends the row of free elements, so the next [`Rows::add`] starts a row of its own below a divider.
    pub fn end_row(&mut self) {
        if self.block.is_empty() {
            return;
        }
        let elements = std::mem::take(&mut self.block);
        let row = row_frame().flex_col().justify_center().gap(px(m::SETTINGS_SPACE_M)).children(elements);
        self.push_row(row);
    }

    /// A finished row into the open card (divided from the one above) or onto the page.
    fn push_row(&mut self, row: Div) {
        let p = self.p;
        match &mut self.card {
            Some(card) => {
                let first = card.is_empty();
                card.push(row.when(!first, |d| d.border_t_1().border_color(p.divider)).into_any_element());
            }
            None => self.column.push(row.into_any_element()),
        }
    }

    /// Starts a page; while searching its title is shown above its first match.
    pub fn page(&mut self, title: &'static str) {
        self.close_card();
        self.pending_section = None;
        self.section_matches = false;
        if self.searching() {
            self.pending_page = Some(title);
        } else {
            self.column.push(
                div()
                    .pb(px(m::SETTINGS_SPACE_S))
                    .text_size(px(m::FONT_HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title)
                    .into_any_element(),
            );
        }
    }

    /// Starts a section with a heading.
    pub fn section(&mut self, title: &'static str) {
        if self.searching() {
            self.pending_section = Some(title);
            self.section_matches = self.matches(title);
        } else {
            self.heading(title);
        }
    }

    fn heading(&mut self, title: &str) {
        self.close_card();
        let gap = if self.first_section { m::SETTINGS_SPACE_M } else { m::SETTINGS_SPACE_XL };
        self.first_section = false;
        if self.anchor == Some(title) {
            self.anchor_ix = Some(self.column.len());
        }
        self.column.push(
            div()
                .pt(px(gap))
                .pb(px(m::SETTINGS_SPACE_M))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned())
                .into_any_element(),
        );
        self.card = Some(Vec::new());
    }

    /// Ends the open card (the next section, page or [`Self::finish`]).
    fn close_card(&mut self) {
        self.end_row();
        let Some(rows) = self.card.take() else { return };
        if !rows.is_empty() {
            self.column.push(group_box(self.p).children(rows).into_any_element());
        }
    }

    /// The page column; call after the last page.
    pub fn finish(mut self) -> Vec<AnyElement> {
        self.close_card();
        self.column
    }

    /// Whether a row described by `texts` is shown; adds pending headings above the first one shown.
    pub fn visible(&mut self, texts: &[&str]) -> bool {
        if self.searching() && !self.section_matches && !texts.iter().any(|t| self.matches(t)) {
            return false;
        }
        if let Some(page) = self.pending_page.take() {
            let gap = if self.shown > 0 { m::SETTINGS_SPACE_XL } else { 0.0 };
            self.close_card();
            self.column.push(
                div()
                    .pt(px(gap))
                    .text_size(px(m::FONT_HEADING - 4.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(page)
                    .into_any_element(),
            );
            self.first_section = true;
        }
        if let Some(section) = self.pending_section.take() {
            self.heading(section);
        }
        self.shown += 1;
        true
    }

    /// Secondary text in the current row of free elements.
    pub fn help(&mut self, text: &str) {
        if !text.is_empty() {
            let p = self.p;
            self.add(help_text(text.to_owned(), p));
        }
    }

    /// A setting row: `label` and `help` on the left, `control` on the right. Call after [`Rows::visible`].
    pub fn setting(&mut self, label: &str, help: &str, control: impl IntoElement) {
        let p = self.p;
        let notes = (!help.is_empty()).then(|| help_text(help.to_owned(), p).into_any_element());
        self.setting_notes(label, notes.into_iter().collect(), control);
    }

    /// [`Rows::setting`] with any elements below the title (help in several parts, an error).
    pub fn setting_notes(&mut self, label: &str, notes: Vec<AnyElement>, control: impl IntoElement) {
        self.end_row();
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(m::SETTINGS_SPACE_S / 2.0))
            .child(label.to_owned())
            .children(notes);
        let row = row_frame().items_center().gap(px(m::SETTINGS_SPACE_L)).child(text).child(control);
        self.push_row(row);
    }

    /// A setting whose control needs the row's full width (a long text field): title and help above it.
    pub fn setting_below(&mut self, label: &str, help: &str, control: impl IntoElement) {
        self.end_row();
        let p = self.p;
        let row = row_frame()
            .flex_col()
            .gap(px(m::SETTINGS_SPACE_M))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(m::SETTINGS_SPACE_S / 2.0))
                    .child(label.to_owned())
                    .when(!help.is_empty(), |d| d.child(help_text(help.to_owned(), p))),
            )
            .child(control);
        self.push_row(row);
    }

    /// A switch for a setting; `set` stores the new value.
    pub fn toggle(&mut self, label: &str, help: &str, value: bool, set: fn(&mut Settings, bool)) {
        self.toggle_enabled(label, help, value, true, set);
    }

    pub fn toggle_enabled(
        &mut self,
        label: &str,
        help: &str,
        value: bool,
        enabled: bool,
        set: fn(&mut Settings, bool),
    ) {
        self.toggle_found_by(label, help, "", value, enabled, set);
    }

    /// [`Rows::toggle_enabled`] that the search also finds by `words` (not shown: other names users look for).
    pub fn toggle_found_by(
        &mut self,
        label: &str,
        help: &str,
        words: &str,
        value: bool,
        enabled: bool,
        set: fn(&mut Settings, bool),
    ) {
        if !self.visible(&[label, help, words]) {
            return;
        }
        let id = SharedString::from(format!("toggle-{label}"));
        let control = switch(id, value, enabled, self.p)
            .when(enabled, |d| d.on_click(move |_, _, cx| update_settings(cx, |s| set(s, !value))));
        self.setting(label, help, control);
    }

    /// A drop-down with `options`; `set` stores the chosen value.
    pub fn choice<T: Copy + PartialEq + 'static>(
        &mut self,
        label: &str,
        help: &str,
        value: T,
        options: &[(T, &str)],
        set: impl Fn(&mut Settings, T) + 'static,
        cx: &mut Context<SettingsDialog>,
    ) {
        let mut texts: Vec<&str> = vec![label, help];
        texts.extend(options.iter().map(|(_, l)| *l));
        if !self.visible(&texts) {
            return;
        }
        let current = options.iter().find(|(v, _)| *v == value).map_or("", |(_, l)| *l).to_owned();
        let set = std::rc::Rc::new(set);
        let options: Vec<(T, SharedString)> =
            options.iter().map(|(v, l)| (*v, SharedString::from(l.to_string()))).collect();
        let control = dropdown(
            &self.menus,
            label.to_owned(),
            current,
            m::SETTINGS_CHOICE_WIDTH,
            self.p,
            |d: &mut SettingsDialog| &mut d.menus,
            move |_| {
                let set = set.clone();
                choice_entries(&options, value, move |v, _, cx| update_settings(cx, |s| set(s, v)))
            },
            cx,
        );
        self.setting(label, help, control);
    }
}

/// Padding and height shared by every row of a card.
fn row_frame() -> Div {
    div().flex().min_h(px(m::SETTINGS_ROW_MIN_H)).px(px(m::SETTINGS_SPACE_L)).py(px(m::SETTINGS_SPACE_M))
}
