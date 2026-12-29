//! Building blocks of the settings pages: section headings with their cards and setting rows that know whether
//! they match the search. A setting row is Fluent style – title and help on the left, its control on the right –
//! and the rows of a card are divided by thin lines. While searching, every page is built through the same
//! [`Rows`]; page titles and section headings appear only above rows that match, so the result reads like the pages
//! themselves, just shorter. Rows collect elements; [`Rows::finish`] returns the page column.

use super::dialog::SettingsDialog;
use super::page::SettingsSection;
use super::search_text::SearchText;
use super::setting_id::{SettingId, SettingsMenu};
use crate::app_state::settings_store::SettingsStore;

use crate::widgets::controls::{group_box, heading, help_styled, switch};
use crate::widgets::dropdown::{OpenMenu, dropdown};
use filemar_core::settings::Settings;
use filemar_i18n::{Choice, t};
use filemar_ui_base::theme::look::{HeadPlace, Titles};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, div,
    prelude::FluentBuilder as _, px,
};
use gpui_popup_menu::MenuItem;
use std::rc::Rc;

/// The section to scroll to, and where its heading landed in the page column.
#[derive(Default)]
struct Anchor {
    section: Option<SettingsSection>,
    at: Option<usize>,
}

/// One option of a drop-down: its label, whether the setting has its value, and what choosing it stores.
pub(crate) struct Offer {
    pub(crate) label: SharedString,
    pub(crate) chosen: bool,
    pub(crate) choose: Rc<dyn Fn(&mut Settings)>,
}

pub(crate) struct Rows<'a> {
    /// The search (`None`: not searching).
    filter: Option<&'a SearchText>,
    p: &'static Palette,
    /// Rows shown so far (searching: matches).
    shown: usize,
    pending_page: Option<&'static str>,
    pending_section: Option<&'static str>,
    /// The current section's heading matches the search: all its rows are shown.
    section_matches: bool,
    first_section: bool,
    column: Vec<AnyElement>,
    /// The finished rows of the open section card.
    card: Option<Vec<AnyElement>>,
    /// The heading of the open card, in the looks that write it into the card's upper line.
    head: Option<Div>,
    /// Free elements of the card's row being built by [`Rows::add`] (lists, buttons, notes).
    block: Vec<AnyElement>,
    /// The open drop-down of the settings window.
    menus: OpenMenu<SettingsMenu>,
    anchor: Anchor,
}

impl<'a> Rows<'a> {
    pub(crate) fn new(filter: Option<&'a SearchText>, p: &'static Palette, menus: OpenMenu<SettingsMenu>) -> Self {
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
            head: None,
            block: Vec::new(),
            menus,
            anchor: Anchor::default(),
        }
    }

    /// The palette the rows are drawn with.
    pub(crate) fn p(&self) -> &'static Palette {
        self.p
    }

    /// Rows shown so far (searching: matches).
    pub(crate) fn shown(&self) -> usize {
        self.shown
    }

    /// The open drop-down of the settings window.
    pub(crate) fn menus(&self) -> &OpenMenu<SettingsMenu> {
        &self.menus
    }

    /// The section to scroll to.
    pub(crate) fn set_anchor(&mut self, section: Option<SettingsSection>) {
        self.anchor.section = section;
    }

    /// Where the section to scroll to landed in the page column, once.
    pub(crate) fn take_anchor_ix(&mut self) -> Option<usize> {
        self.anchor.at.take()
    }

    pub(crate) fn searching(&self) -> bool {
        self.filter.is_some()
    }

    fn matches(&self, text: &str) -> bool {
        self.filter.is_some_and(|f| f.matches(text))
    }

    /// `text` with the search's matches marked (accent tint behind them); as it is while not searching.
    fn marked(&self, text: &str) -> StyledText {
        let ranges = self.filter.map(|f| f.ranges(text)).unwrap_or_default();
        let style = HighlightStyle {
            background_color: Some(self.p.selection_tint().into()),
            color: Some(self.p.text.into()),
            ..Default::default()
        };
        StyledText::new(text.to_owned()).with_highlights(ranges.into_iter().map(|r| (r, style)))
    }

    /// Secondary text with the search's matches marked.
    fn help_marked(&self, text: &str) -> Div {
        help_styled(self.marked(text), self.p)
    }

    /// Adds a free element to the open card's current row (or to the page when no card is open). Consecutive
    /// elements share one row; a setting row or [`Rows::end_row`] ends it.
    pub(crate) fn add(&mut self, element: impl IntoElement) {
        let element = element.into_any_element();
        if self.card.is_some() {
            self.block.push(element);
        } else {
            self.column.push(element);
        }
    }

    /// Ends the row of free elements, so the next [`Rows::add`] starts a row of its own below a divider.
    pub(crate) fn end_row(&mut self) {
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
                let ruled = !card.is_empty() && p.look.sizes().group.ruled;
                card.push(
                    row.px(px(p.look.sizes().group.inset))
                        .when(ruled, |d| d.border_t_1().border_color(p.divider))
                        .into_any_element(),
                );
            }
            None => self.column.push(row.px(px(m::SETTINGS_SPACE_L)).into_any_element()),
        }
    }

    /// Starts a page; while searching its title is shown above its first match.
    pub(crate) fn page(&mut self, title: &'static str) {
        self.close_card();
        self.pending_section = None;
        self.section_matches = false;
        if self.searching() {
            self.pending_page = Some(title);
        } else {
            // The page's title is where the dialog is taken to move it, though it scrolls with the page.
            self.column.push(
                div()
                    .pb(px(m::SETTINGS_SPACE_S))
                    .on_mouse_down(MouseButton::Left, |_, window, cx| crate::widgets::modal::grab(window, cx))
                    .child(heading(title, m::FONT_HEADING, self.p))
                    .into_any_element(),
            );
        }
    }

    /// Starts a section with a heading.
    pub(crate) fn section(&mut self, title: &'static str) {
        self.section_at(title, None);
    }

    /// Starts one of the sections other windows open the settings at.
    pub(crate) fn section_of(&mut self, section: SettingsSection) {
        self.section_at(t(section.title()), Some(section));
    }

    fn section_at(&mut self, title: &'static str, section: Option<SettingsSection>) {
        if self.searching() {
            self.pending_section = Some(title);
            self.section_matches = self.matches(title);
        } else {
            self.heading(title, section);
        }
    }

    fn heading(&mut self, title: &str, section: Option<SettingsSection>) {
        self.close_card();
        let form = self.p.look.sizes().group;
        let gap = if self.first_section { form.below_title } else { m::SETTINGS_SPACE_XL };
        self.first_section = false;
        if section.is_some() && self.anchor.section == section {
            self.anchor.at = Some(self.column.len());
        }
        let title = div().text_size(px(form.head_size)).font_weight(form.head_weight).child(self.marked(title));
        match form.head {
            HeadPlace::Above => {
                self.column.push(title.pt(px(gap)).pb(px(m::SETTINGS_SPACE_M)).into_any_element());
            }
            HeadPlace::InLine => {
                self.column.push(div().flex_none().h(px(gap)).into_any_element());
                self.head = Some(title);
            }
        }
        self.card = Some(Vec::new());
    }

    /// Ends the open card (the next section, page or [`Self::finish`]).
    fn close_card(&mut self) {
        self.end_row();
        /// How far the heading in the upper line of a box stands from its corner, and its space at either end.
        const HEAD_LEFT: f32 = 10.0;
        const HEAD_PAD: f32 = 4.0;
        let (head, Some(rows)) = (self.head.take(), self.card.take()) else { return };
        if rows.is_empty() {
            return;
        }
        let p = self.p;
        let Some(head) = head else {
            self.column.push(group_box(p).children(rows).into_any_element());
            return;
        };
        let line = p.look.sizes().group.head_size * Titles::LINE;
        let head = head.absolute().top_0().left(px(HEAD_LEFT)).px(px(HEAD_PAD)).line_height(px(line)).bg(p.layer);
        let boxed = group_box(p).pt(px(line / 2.0)).children(rows);
        self.column.push(div().relative().pt(px(line / 2.0)).child(boxed).child(head).into_any_element());
    }

    /// The page column; call after the last page.
    pub(crate) fn finish(mut self) -> Vec<AnyElement> {
        self.close_card();
        self.column
    }

    /// Whether a row described by `texts` is shown; adds pending headings above the first one shown.
    pub(crate) fn visible(&mut self, texts: &[&str]) -> bool {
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
                    .child(self.marked(page))
                    .into_any_element(),
            );
            self.first_section = true;
        }
        // While searching the window scrolls nowhere: no heading is an anchor.
        if let Some(section) = self.pending_section.take() {
            self.heading(section, None);
        }
        self.shown += 1;
        true
    }

    /// Secondary text in the current row of free elements.
    pub(crate) fn help(&mut self, text: &str) {
        if !text.is_empty() {
            self.add(self.help_marked(text));
        }
    }

    /// A setting row: `label` and `help` on the left, `control` on the right. Call after [`Rows::visible`].
    pub(crate) fn setting(&mut self, label: &str, help: &str, control: impl IntoElement) {
        let notes = (!help.is_empty()).then(|| self.help_marked(help).into_any_element());
        self.setting_notes(label, notes.into_iter().collect(), control);
    }

    /// [`Rows::setting`] for a setting that belongs to the one above it (an account of a provider): indented.
    pub(crate) fn setting_under(&mut self, label: &str, help: &str, control: impl IntoElement) {
        let notes = (!help.is_empty()).then(|| self.help_marked(help).into_any_element());
        self.setting_row(label, notes.into_iter().collect(), control, m::SETTINGS_SPACE_L);
    }

    /// [`Rows::setting`] with any elements below the title (help in several parts, an error).
    pub(crate) fn setting_notes(&mut self, label: &str, notes: Vec<AnyElement>, control: impl IntoElement) {
        self.setting_row(label, notes, control, 0.0);
    }

    /// A setting row whose text starts `indent` pixels in.
    fn setting_row(&mut self, label: &str, notes: Vec<AnyElement>, control: impl IntoElement, indent: f32) {
        self.end_row();
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .pl(px(indent))
            .gap(px(m::SETTINGS_SPACE_S / 2.0))
            .child(self.marked(label))
            .children(notes);
        let row = row_frame().items_center().gap(px(m::SETTINGS_SPACE_L)).child(text).child(control);
        self.push_row(row);
    }

    /// A setting whose control needs the row's full width (a long text field): title and help above it.
    pub(crate) fn setting_below(&mut self, label: &str, help: &str, control: impl IntoElement) {
        self.end_row();
        let row = row_frame()
            .flex_col()
            .gap(px(m::SETTINGS_SPACE_M))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(m::SETTINGS_SPACE_S / 2.0))
                    .child(self.marked(label))
                    .when(!help.is_empty(), |d| d.child(self.help_marked(help))),
            )
            .child(control);
        self.push_row(row);
    }

    /// A switch for setting `id`; `set` stores the new value.
    pub(crate) fn toggle(
        &mut self,
        id: impl Into<SettingId>,
        label: &str,
        help: &str,
        value: bool,
        set: impl Fn(&mut Settings, bool) + 'static,
    ) {
        self.toggle_found_by(id, label, help, "", value, set);
    }

    /// [`Rows::toggle`] that the search also finds by `words` (not shown: other names users look for).
    pub(crate) fn toggle_found_by(
        &mut self,
        id: impl Into<SettingId>,
        label: &str,
        help: &str,
        words: &str,
        value: bool,
        set: impl Fn(&mut Settings, bool) + 'static,
    ) {
        if !self.visible(&[label, help, words]) {
            return;
        }
        let control = switch(id.into(), value, true, self.p)
            .on_click(move |_, _, cx| SettingsStore::update(cx, |s| set(s, !value)));
        self.setting(label, help, control);
    }

    /// A drop-down for setting `id` of every value of `T` showing `value`; `set` stores the chosen value.
    pub(crate) fn choice<T: Choice>(
        &mut self,
        id: impl Into<SettingId>,
        label: &str,
        help: &str,
        value: T,
        set: impl Fn(&mut Settings, T) + 'static,
        cx: &mut Context<SettingsDialog>,
    ) {
        let options: Vec<(T, &str)> = T::ALL.iter().map(|&v| (v, t(v.label()))).collect();
        self.choice_among(id, label, help, &value, &options, set, cx);
    }

    /// A drop-down for setting `id` of `options` (value and label, a list known only while the program runs) showing
    /// `value`; `set` stores the chosen value.
    #[allow(
        clippy::too_many_arguments,
        reason = "a setting row gets its id, texts, value, options and setter; a struct per call would add nothing"
    )]
    pub(crate) fn choice_among<T: Clone + PartialEq + 'static>(
        &mut self,
        id: impl Into<SettingId>,
        label: &str,
        help: &str,
        value: &T,
        options: &[(T, &str)],
        set: impl Fn(&mut Settings, T) + 'static,
        cx: &mut Context<SettingsDialog>,
    ) {
        let set = Rc::new(set);
        let offers = options
            .iter()
            .map(|(v, text)| {
                let (v, set) = (v.clone(), set.clone());
                let chosen = v == *value;
                Offer {
                    label: SharedString::from(text.to_string()),
                    chosen,
                    choose: Rc::new(move |s| set(s, v.clone())),
                }
            })
            .collect();
        self.choose_from(id.into(), label, help, offers, cx);
    }

    /// A drop-down for setting `id` of `offers`, showing the chosen one's label.
    pub(crate) fn choose_from(
        &mut self,
        id: SettingId,
        label: &str,
        help: &str,
        offers: Vec<Offer>,
        cx: &mut Context<SettingsDialog>,
    ) {
        self.choose_from_each(label, help, vec![(id, offers)], cx);
    }

    /// Drop-downs side by side that share a row's width, each with the setting it is for.
    pub(crate) fn choose_from_each(
        &mut self,
        label: &str,
        help: &str,
        drop_downs: Vec<(SettingId, Vec<Offer>)>,
        cx: &mut Context<SettingsDialog>,
    ) {
        let mut texts: Vec<&str> = vec![label, help];
        texts.extend(drop_downs.iter().flat_map(|(_, offers)| offers).map(|o| o.label.as_ref()));
        if !self.visible(&texts) {
            return;
        }
        let gaps = m::SETTINGS_SPACE_M * drop_downs.len().saturating_sub(1) as f32;
        let width = (m::SETTINGS_CHOICE_WIDTH - gaps) / drop_downs.len().max(1) as f32;
        let controls: Vec<AnyElement> =
            drop_downs.into_iter().map(|(id, offers)| self.drop_down(id, offers, width, cx)).collect();
        self.setting(label, help, div().flex().flex_none().gap(px(m::SETTINGS_SPACE_M)).children(controls));
    }

    fn drop_down(&self, id: SettingId, offers: Vec<Offer>, width: f32, cx: &mut Context<SettingsDialog>) -> AnyElement {
        let current = offers.iter().find(|o| o.chosen).map(|o| o.label.clone()).unwrap_or_default();
        let offers = Rc::new(offers);
        dropdown(
            &self.menus,
            SettingsMenu::Setting(id),
            current,
            width,
            self.p,
            SettingsDialog::menus_mut,
            move |_| {
                (offers.iter())
                    .map(|o| {
                        let choose = o.choose.clone();
                        MenuItem::new(o.label.clone(), move |_, cx| SettingsStore::update(cx, |s| choose(s)))
                            .checked(o.chosen)
                            .into()
                    })
                    .collect()
            },
            cx,
        )
    }
}

/// Padding and height shared by every row of a card.
fn row_frame() -> Div {
    div().flex().min_h(px(m::SETTINGS_ROW_MIN_H)).py(px(m::SETTINGS_SPACE_M))
}
