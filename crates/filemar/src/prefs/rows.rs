//! Building blocks of the settings pages: section headings with their cards and setting rows that know whether
//! they match the search. While searching, every page is built through the same [`Rows`]; page titles and section
//! headings appear only above rows that match, so the result reads like the pages themselves, just shorter.
//! Rows collect elements; [`Rows::finish`] returns the page column.

use super::SettingsDialog;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::checkbox;
use crate::widgets::controls::{group_box, help_text, label_column};
use crate::widgets::dropdown::{OpenMenu, choice_entries, dropdown};
use filemar_core::settings::Settings;
use gpui::{
    AnyElement, App, BorrowAppContext as _, Context, FontWeight, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

/// Changes the settings, saves them and lets every window follow.
pub fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    cx.update_global::<Shared, _>(|s, _| {
        f(&mut s.settings);
        s.save_settings();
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
    /// The open section card's rows.
    card: Option<Vec<AnyElement>>,
    /// The open drop-down of the settings window.
    pub menus: OpenMenu,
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
            menus,
        }
    }

    pub fn searching(&self) -> bool {
        !self.filter.is_empty()
    }

    fn matches(&self, text: &str) -> bool {
        text.to_lowercase().contains(self.filter)
    }

    /// Adds an element to the open card (or the page when no card is open).
    pub fn add(&mut self, element: impl IntoElement) {
        let element = element.into_any_element();
        match &mut self.card {
            Some(card) => card.push(element),
            None => self.column.push(element),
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
                div().text_size(px(m::FONT_HEADING)).font_weight(FontWeight::SEMIBOLD).child(title).into_any_element(),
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
        let gap = if self.first_section { 6.0 } else { m::SETTINGS_SECTION_GAP };
        self.first_section = false;
        self.column.push(
            div().pt(px(gap)).pb(px(6.0)).font_weight(FontWeight::SEMIBOLD).child(title.to_owned()).into_any_element(),
        );
        self.card = Some(Vec::new());
    }

    /// Ends the open card (the next section, page or [`Self::finish`]).
    fn close_card(&mut self) {
        let Some(rows) = self.card.take() else { return };
        self.column.push(group_box(self.p).children(rows).into_any_element());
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
            let gap = if self.shown > 0 { m::SETTINGS_SECTION_GAP } else { 0.0 };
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

    /// Secondary text below a check box, starting where its label starts.
    pub fn help(&mut self, text: &str) {
        self.help_at(text, m::SETTINGS_HELP_INDENT);
    }

    /// Secondary text below a setting, `indent` points in.
    pub fn help_at(&mut self, text: &str, indent: f32) {
        if !text.is_empty() {
            let p = self.p;
            self.add(help_text(text.to_owned(), p).pl(px(indent)).mt(px(-4.0)));
        }
    }

    /// A check box for a setting; `set` stores the new value.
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
        let p = self.p;
        let id = SharedString::from(format!("toggle-{label}"));
        let box_ = checkbox(id, value, label.to_owned(), p)
            .when(!enabled, |d| d.text_color(p.text_tertiary))
            .when(enabled, |d| d.on_click(move |_, _, cx| update_settings(cx, |s| set(s, !value))));
        self.add(box_);
        self.help(help);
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
        self.add(
            div().flex().items_center().child(label_column(label.to_owned(), m::SETTINGS_LABEL_WIDTH)).child(control),
        );
        self.help_at(help, 0.0);
    }

    /// A row with a label column and a control.
    pub fn labeled(&mut self, label: &str, control: impl IntoElement) {
        self.add(
            div().flex().items_center().child(label_column(label.to_owned(), m::SETTINGS_LABEL_WIDTH)).child(control),
        );
    }
}
