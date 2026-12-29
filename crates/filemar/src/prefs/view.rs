//! Drawing of the settings window: search box and page list on the left, the page (or the search results over
//! all pages) on the right in a scroll area, "Close" at the bottom. Keys: Esc clears the search or closes, Tab
//! moves through the search box, the page list (one stop, like a list in Windows: Up, Down, Home and End choose the
//! page) and the page's controls, a recorded shortcut takes every key first.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::page::Page;
use super::rows::Rows;
use super::search_text::SearchText;
use super::{
    about, backup, clear_data, cloud, cloud_rsync, custom, custom_shells, dates, favorites, files, folder_apps, groups,
    icons, pages, saved_searches, sections, shortcuts, tags, updates, view_rows,
};
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{help_text, nav_item};
use crate::widgets::{button, modal, scroll, text_field};
use filemar_core::keys::Key;
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::look::{Dress as _, PageListForm, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        // The language may have changed since the field was made.
        self.search().update(cx, |s, _| s.set_placeholder(t("prefs.find_settings")));
        let screen = window.viewport_size();
        let width = m::SETTINGS_WIDTH.min(f32::from(screen.width) - 96.0);
        let height = m::SETTINGS_HEIGHT.min(f32::from(screen.height) - 96.0);
        let (column, hits) = page_column(self, p, window, cx);
        let content = scroll::scroll_y("settings-page", self.scroll(), p)
            .flex_1()
            .min_h_0()
            // The scroll bar runs in the dialog's padding: the cards end where the footer's button does.
            .mr(px(-m::SETTINGS_SPACE_L))
            .pr(px(scroll::room(p).max(m::SETTINGS_SPACE_L)))
            .children(column);
        modal::dialog_frame(width, p, cx)
            .id("settings")
            .h(px(height))
            .track_focus(self.focus())
            .on_key_down(cx.listener(key_down))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(m::SETTINGS_SPACE_M))
                    .children(beside_page(nav(self, hits.as_ref(), p, window, cx), p))
                    .child(div().flex().flex_col().flex_1().min_w_0().child(content).child(footer(p, cx))),
            )
            .children(self.parts().tags.picker().map(|pick| pick.overlay(p, window, cx)))
    }
}

fn key_down(d: &mut SettingsDialog, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<SettingsDialog>) {
    if d.captures_keys() {
        cx.stop_propagation();
        if d.parts_mut().shortcuts.capture(&e.keystroke, cx) {
            cx.notify();
        }
        cx.notify();
        return;
    }
    match Key::of(&e.keystroke) {
        Some(Key::Escape) => {
            if d.search().read(cx).text().is_empty() {
                cx.emit(SettingsEvent::Close);
            } else {
                d.search().update(cx, |s, cx| s.set_text("", cx));
            }
        }
        _ => return,
    }
    cx.stop_propagation();
    cx.notify();
}

/// The page list `nav` on the look's ground for it, which reaches `reach` beyond the list at the left, above and below.
fn on_ground(nav: Div, reach: f32, p: &Palette) -> Div {
    let ground = div()
        .absolute()
        .top(px(-reach))
        .bottom(px(-reach))
        .left(px(-reach))
        .right(px(-m::SETTINGS_SPACE_M))
        .dress(&p.surface(Part::PageList, State::Rest));
    div().relative().flex().flex_none().child(ground).child(nav.relative())
}

/// The page list `nav` with what tells it from the page.
fn beside_page(nav: Div, p: &Palette) -> Vec<Div> {
    /// The dialog's padding, which a pane fills.
    const REACH: f32 = m::DIALOG_PADDING as f32;
    let divided = |line: Div| line.mx(px(m::SETTINGS_SPACE_M));
    match p.look.sizes().page_list {
        PageListForm::Divided => vec![nav, divided(div().w(px(1.0)).h_full().bg(p.divider))],
        PageListForm::Pane => vec![on_ground(nav, REACH, p), divided(div())],
        PageListForm::Card { inset } => vec![on_ground(nav, REACH - inset, p), divided(div())],
    }
}

/// The search box and the page list; while searching (`hits`) each page shows how many settings on it match, and a
/// page without any is dimmed.
fn nav(
    d: &mut SettingsDialog,
    hits: Option<&SearchHits>,
    p: &Palette,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Div {
    let searching = hits.is_some();
    let mut nav = div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(m::SETTINGS_NAV_WIDTH))
        .gap(px(m::SETTINGS_SPACE_S / 2.0))
        .child(text_field(d.search(), p, window, cx).mb(px(m::SETTINGS_SPACE_M)));
    for page in Page::ALL.into_iter() {
        let selected = !searching && page == d.page();
        let color = p.surface(Part::PageEntry, State::toggle(selected, true)).ink_or(p.text);
        let found = hits.map(|h| h.on(page));
        let badge = found.filter(|&n| n > 0).map(|n| SharedString::from(n.to_string()));
        let item = nav_item(("page", page as usize), icons::page_icon(page, color), page.title(), badge, selected, p)
            .when(found == Some(0), |item| item.opacity(0.45));
        // Only the shown page's entry is a Tab stop; a click on another one moves it there.
        let item = if page == d.page() {
            item.focus_handle(d.nav_focus()).on_key_down(cx.listener(nav_key))
        } else {
            item.passive()
        };
        nav = nav.child(item.on_click(cx.listener(move |this, _, window, cx| {
            window.focus(this.nav_focus(), cx);
            this.show_page(page, window, cx);
        })));
    }
    nav
}

/// Up, Down, Home and End on the page list show the page above, below, first or last; the list is never
/// taller than the window, so Page Up / Page Down go to the first / last page (Explorer).
fn nav_key(d: &mut SettingsDialog, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<SettingsDialog>) {
    let Some(mv) = gpui_popup_menu::Move::of_keystroke(&e.keystroke) else { return };
    let pages: Vec<Page> = Page::ALL.into_iter().collect();
    let at = pages.iter().position(|&page| page == d.page()).unwrap_or(0);
    let Some(to) = gpui_popup_menu::Rows::new(pages.len(), pages.len()).step(Some(at), mv) else { return };
    cx.stop_propagation();
    let searching = !d.search().read(cx).text().trim().is_empty();
    if let Some(&page) = pages.get(to)
        && (to != at || searching)
    {
        d.show_page(page, window, cx);
        // `show_page` gives the Shortcuts page's recorder the focus; the list keeps it while it is walked.
        window.focus(d.nav_focus(), cx);
    }
}

fn footer(p: &Palette, cx: &mut Context<SettingsDialog>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_end()
        .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
        // The page scrolls away under this line.
        .border_t_1()
        .border_color(p.divider_on(p.popup))
        .pt(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
        .child(help_text(t("prefs.changes_take_effect_immediately"), p))
        .child(button("close", t("common.close"), p).on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Close))))
}

/// How many settings matched the search on each page.
struct SearchHits(Vec<(Page, usize)>);

impl SearchHits {
    fn on(&self, page: Page) -> usize {
        self.0.iter().find(|(p, _)| *p == page).map_or(0, |&(_, n)| n)
    }
}

/// The shown page, or every page through the search filter, headed by what was searched and how much matched (an
/// accent line); and while searching, what matched on each page.
fn page_column(
    d: &mut SettingsDialog,
    p: &'static Palette,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> (Vec<AnyElement>, Option<SearchHits>) {
    let search = SearchText::new(d.search().read(cx).text());
    let mut rows = Rows::new(search.as_ref(), p, d.menus());
    if !rows.searching() {
        rows.set_anchor(d.anchor());
    }
    // One copy per render, not one per page (the pages need `cx` while they read the settings).
    let settings = SettingsStore::read(cx).clone();
    let mut hits = None;
    let mut header = None;
    if let Some(search) = &search {
        let mut per_page = Vec::new();
        for page in Page::ALL.into_iter() {
            let before = rows.shown();
            page_rows(d, page, &settings, &mut rows, window, cx);
            per_page.push((page, rows.shown() - before));
        }
        let total = rows.shown();
        if total == 0 {
            let text = filemar_i18n::tf!("prefs.no_settings_match", search.typed());
            rows.add(div().pt(px(m::SETTINGS_SPACE_XL)).text_color(p.text_secondary).child(text));
        } else {
            let text = filemar_i18n::tn!("prefs.settings_matching", total, total, search.typed());
            let line = div().pb(px(m::SETTINGS_SPACE_L)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent);
            header = Some(line.child(text).into_any_element());
        }
        hits = Some(SearchHits(per_page));
    } else {
        page_rows(d, d.page(), &settings, &mut rows, window, cx);
        // Opened for one section: scrolled there once its heading is laid out.
        if let Some(ix) = rows.take_anchor_ix() {
            d.anchor_reached(ix);
        }
    }
    let mut column = rows.finish();
    if let Some(header) = header {
        column.insert(0, header);
    }
    column.push(div().flex_none().h(px(m::SETTINGS_SPACE_L)).into_any_element());
    (column, hits)
}

fn page_rows(
    d: &mut SettingsDialog,
    page: Page,
    s: &Settings,
    r: &mut Rows,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    r.page(page.title());
    match page {
        Page::General => pages::general(r, s, d, cx),
        Page::Appearance => {
            pages::appearance(r, s, d, cx);
            files::panes(r, s);
        }
        Page::Files => {
            files::files(r, s, cx);
            folder_apps::rows(d, r, s, window, cx);
        }
        Page::View => {
            files::view(r, s, d, cx);
            dates::rows(r, s, d, window, cx);
        }
        Page::SpecialViews => {
            view_rows::pages(r, s, d, cx);
        }
        Page::Navigation => {
            sections::sections(r, s);
            favorites::favorites(d, r, s, cx);
            if let Some(host) = d.hosts().tag.clone() {
                tags::rows(d, r, s, host, window, cx);
            }
            saved_searches::rows(d, r, s, cx);
        }
        Page::Shell => {
            files::shell(r, s, cx);
            custom_shells::rows(d, r, s, window, cx);
        }
        Page::Cloud => {
            cloud::rows(r, s, cx);
            cloud_rsync::rows(d, r, s, window, cx);
        }
        Page::Windows => {
            pages::windows(r, s, cx);
            let host = d.hosts().group.clone();
            groups::rows(d, r, host, window, cx);
            pages::instances(r, s);
        }
        Page::Shortcuts => {
            shortcuts::rows(d, r, s, window, cx);
            view_rows::keys(r, s, d, cx);
        }
        Page::Commands => custom::rows(d, r, s, window, cx),
        Page::Expert => {
            pages::motion(r, s, cx);
            pages::folder_views(r, s, cx);
        }
        Page::Updates => updates::rows(r, s, d, window, cx),
        Page::Settings => {
            backup::rows(d, r, s, cx);
            backup::folder_rows(r, cx);
            clear_data::rows(d, r, cx);
        }
        Page::About => {
            about::rows(r, &d.parts().renderer);
        }
    }
}
