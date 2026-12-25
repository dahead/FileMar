//! The search box at the right end of the navigation bar (`crate::find`): a scope button with the magnifier, the
//! text field, a spinner while a search runs, the clear button and the subfolders toggle (search below the folder
//! or only in it). It edits the active tab's list: typing filters
//! or searches, Enter searches at once, Esc clears (or leaves the box when there is nothing to clear), Down gives
//! the list the keyboard. Ctrl+F / Ctrl+Shift+F / Ctrl+Shift+I focus it with their scope.

use super::dialog;
use super::part::{MenuRequest, WinCx, WindowRequest};
use super::search_ui;
use super::search_ui::SearchUi;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::find;
use crate::list::Scope;
use crate::widgets::{Tooltip, pen};
use filemar_core::keys::Key;
use filemar_core::toolbar::ToolbarGroup;
use filemar_i18n::t;
use filemar_ui_base::keys::AsKeystroke;
use filemar_ui_base::theme::look::{Dress as _, Part, Seat, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, ClickEvent, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, point, prelude::FluentBuilder as _, px,
};
use gpui_popup_menu::{MenuEntry, MenuItem, MenuSize};
use std::f32::consts::TAU;

impl SearchUi {
    /// The search box for the active tab's list (`None` for a tab without a list).
    pub(super) fn search_box(&mut self, wcx: &mut WinCx<'_, '_>) -> Option<AnyElement> {
        let list = wcx.read.active_list()?;
        let pane = wcx.read.active_pane()?;
        let (window, cx) = (&mut *wcx.window, &mut *wcx.cx);
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let (text, scope, running, saved) = {
            let l = list.read(cx);
            (l.find().text().to_owned(), l.find().scope(), l.is_search_running(), l.in_saved_search())
        };
        let subfolders_on = scope.subfolders();
        let input = self.search_box_input(&text, scope, saved, cx);
        let focused = input.read(cx).is_focused(window);
        let hover = mix(p.content, p.text, 0.07);
        let pressed = mix(p.content, p.text, 0.12);
        let scope_button = div()
            .id("find_scope")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(2.0))
            .w(px(34.0))
            .h(px(p.look.sizes().bar_field - 6.0))
            .ml(px(2.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(find::magnifier(p.text_secondary));
        // In a saved search's view the box only filters: no scopes to choose from.
        let scope_button = if saved {
            scope_button.tooltip(Tooltip::text(t("find.filter_results_placeholder")))
        } else {
            scope_button
                .tooltip(Tooltip::text(filemar_i18n::tf!("find.search_in_value", scope.label())))
                .on_click(cx.listener(move |root, e: &ClickEvent, window, cx| {
                    root.with_part(search_ui::at, window, cx, |s, wcx| s.scope_menu(scope, e, wcx))
                }))
                .child(find::chevron(p.text_tertiary))
        };
        let field = div().flex_1().min_w_0().px(px(4.0)).child(input);
        // Search the subfolders too (on: highlighted); a toggle like the options in a browser's or editor's find box.
        let toggle_pane = pane.clone();
        let toggled = p.surface(Part::ToolButton(Seat::Alone), State::Chosen);
        let subfolders = div()
            .id("find_subfolders")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(p.look.sizes().bar_field - 8.0))
            .mr(px(4.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
            .when(subfolders_on, |d| d.dress(&toggled))
            .tooltip(Tooltip::text(if subfolders_on { t("find.subfolders_on") } else { t("find.subfolders_off") }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |_, _, _, cx| {
                toggle_pane.update(cx, |p, cx| p.set_find_subfolders(!subfolders_on, cx));
            }))
            .child(find::subfolders(if subfolders_on { toggled.mark_or(p.accent) } else { p.text_secondary }));
        let clear = (!text.is_empty()).then(|| {
            div()
                .id("find_clear")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(p.look.sizes().bar_field - 8.0))
                .mr(px(2.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .tooltip(Tooltip::text(format!("{}  {}", t("find.clear"), Key::Escape.label())))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |_, _, _, cx| {
                    pane.update(cx, |p, cx| p.clear_find(cx));
                }))
                .child(find::cross(p.text_secondary))
        });
        let frame = div()
            .id("find_box")
            .flex()
            .items_center()
            .w_full()
            .h(px(p.look.sizes().bar_field))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .border_1()
            .dress(&p.surface(Part::BarField, if focused { State::Focused } else { State::Rest }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, _, window, cx| {
                root.with_part(search_ui::at, window, cx, |s, wcx| s.focus_search_box(wcx.window, wcx.cx))
            }))
            .child(scope_button)
            .child(field)
            .when(running, |d| d.child(spinner(p).mr(px(4.0))))
            .children(clear)
            .when(!saved, |d| d.child(subfolders));
        Some(frame.into_any_element())
    }

    /// The menu of the magnifier button: "Search in" this folder, subfolders or file contents, then the saved searches.
    fn scope_menu(&mut self, scope: Scope, e: &ClickEvent, wcx: &mut WinCx<'_, '_>) {
        let cx = &mut *wcx.cx;
        let weak = cx.weak_entity();
        let filter_field = wcx.read.toolbar_group_shown(ToolbarGroup::Filter, cx);
        let mut entries = vec![MenuItem::note(t("find.search_in")).into()];
        for s in Scope::CHOICES {
            let weak = weak.clone();
            entries.push(
                MenuItem::new(s.label(), move |window, cx| {
                    let _ = weak.update(cx, |root, cx| {
                        root.with_part(search_ui::at, window, cx, |search, wcx| search.focus_search(s, wcx))
                    });
                })
                .checked(scope.is(s))
                .shortcut(
                    match s {
                        Scope::Folder => super::filter_field::folder_scope_shortcut(filter_field, cx),
                        _ => crate::commands::keymap::applying(s.command(), cx),
                    }
                    .map(AsKeystroke::keystroke),
                )
                .into(),
            );
        }
        // The saved searches live next to the search: keep this one, open one, manage them.
        entries.push(MenuEntry::Separator);
        let new = Command::get(Cmd::NewSavedSearch);
        let run = weak.clone();
        entries.push(
            crate::command_menu::item(
                new,
                move |window, cx| {
                    let _ = run.update(cx, |root, cx| root.run_command(Cmd::NewSavedSearch, window, cx));
                },
                cx,
            )
            .into(),
        );
        let manage = weak.clone();
        entries.push(
            MenuItem::new(t("find.manage_saved_searches"), move |window, cx| {
                let _ = manage.update(cx, |root, cx| {
                    let at = crate::prefs::SettingsSection::SavedSearches;
                    root.with_part(dialog::at, window, cx, |d, wcx| d.open_settings(at, wcx));
                });
            })
            .into(),
        );
        entries.extend(super::saved_searches::go_menu(wcx.read, &cx.entity(), cx));
        let at = point(e.position().x - px(14.0), e.position().y + px(14.0));
        wcx.request(WindowRequest::Menu(MenuRequest::Entries(entries, at, Some(MenuSize::wide(px(240.0))))));
    }
}

/// A small spinning arc (a search is running); asks for frames only while shown.
fn spinner(p: &Palette) -> gpui::Div {
    let color = p.text_secondary;
    div().flex_none().size(px(14.0)).child(filemar_ui_base::anim::looping(
        div().size(px(14.0)),
        m::SPINNER_PERIOD,
        move |d, t| {
            d.child(pen::icon(14.0, color, move |pen| {
                pen.set_width(1.6);
                let start = t * TAU;
                let points: Vec<(f32, f32)> = (0..=18)
                    .map(|i| start + i as f32 / 18.0 * TAU * 0.75)
                    .map(|a| (a.cos() * 5.5, a.sin() * 5.5))
                    .collect();
                pen.polyline(&points);
            }))
        },
    ))
}
