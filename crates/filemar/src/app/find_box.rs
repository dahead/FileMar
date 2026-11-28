//! The search box at the right end of the navigation bar (`crate::find`): a scope button with the magnifier, the
//! text field, a spinner while a search runs, the clear button and the subfolders toggle (search below the folder
//! or only in it). It edits the active tab's list: typing filters
//! or searches, Enter searches at once, Esc clears (or leaves the box when there is nothing to clear), Down gives
//! the list the keyboard. Ctrl+F / Ctrl+Shift+F / Ctrl+Shift+I focus it with their scope.

use super::Root;
use crate::anim::Anim;
use crate::commands::{Cmd, Command};
use crate::find::{self, FindUi};
use crate::list::Scope;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::menu::MenuEntry;
use crate::widgets::{InputEvent, TextInput, Tooltip, pen};
use filemar_core::i18n::t;
use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, point, prelude::FluentBuilder as _,
    px,
};
use std::f32::consts::TAU;

impl Root {
    /// The search UI's state with its text field (created with the window).
    pub(super) fn new_find(window: &mut Window, cx: &mut Context<Self>) -> FindUi {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(find::placeholder(Scope::Folder));
            input.forward_keys = true;
            input
        });
        let subscription =
            cx.subscribe_in(&input, window, |root, _, e: &InputEvent, window, cx| root.find_event(e, window, cx));
        let (filter, filter_subscription) = Self::new_filter_field(window, cx);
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

    /// Ctrl+F / Ctrl+Shift+F / Ctrl+Shift+I and the scope menu: the box gets the keyboard with `scope`.
    pub(super) fn focus_search(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.tabs.active_list().cloned() else { return };
        if self.chrome.tab_only {
            return;
        }
        // The tab's bar acts on the tab's list.
        list.update(cx, |l, cx| {
            l.focus_find(scope, cx);
            l.take_find_focus();
        });
        self.chrome.nav.edit = None;
        let input = self.find.input.clone();
        input.update(cx, |i, cx| i.select_all(cx));
        TextInput::focus(&input, window, cx);
        cx.notify();
    }

    /// The search box has the keyboard.
    pub(super) fn search_focused(&self, window: &Window, cx: &gpui::App) -> bool {
        self.find.input.read(cx).is_focused(window)
    }

    fn find_event(&mut self, e: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.tabs.active_list().cloned() else { return };
        match e {
            InputEvent::Changed => {
                let text = self.find.input.read(cx).text().to_owned();
                list.update(cx, |l, cx| l.set_find_text(&text, cx));
            }
            InputEvent::Submit => list.update(cx, |l, cx| l.submit_find(cx)),
            InputEvent::Cancel => {
                let l = list.read(cx);
                if l.find().is_active() || l.search_scope().is_some() {
                    list.update(cx, |l, cx| l.clear_find(cx));
                } else {
                    self.focus_list(window, cx);
                }
            }
            InputEvent::Key(crate::commands::key::Key::ArrowDown) => list.update(cx, |l, cx| l.focus_items(window, cx)),
            InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste | InputEvent::Blur => {}
        }
        cx.notify();
    }

    /// The search box, `width` wide, for the active tab's list (`None` for a tab without a list).
    pub(super) fn search_box_slot(
        &mut self,
        _width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let list = self.tabs.active_list().cloned()?;
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let (text, scope, recursive, running, saved) = {
            let l = list.read(cx);
            (l.find().text.clone(), l.find().scope, l.find().recursive, l.is_search_running(), l.in_saved_search())
        };
        // The list changes its text itself too (a new folder resets it, Esc clears it).
        let input = self.find.input.clone();
        if input.read(cx).text() != text || self.find.placeholder_scope != Some(scope) || self.find.saved != saved {
            self.find.placeholder_scope = Some(scope);
            self.find.saved = saved;
            input.update(cx, |i, cx| {
                if i.text() != text {
                    i.set_text(text.clone(), cx);
                }
                // A saved search's view only filters its results.
                i.set_placeholder(if saved { t("find.filter_results_placeholder") } else { find::placeholder(scope) });
            });
        }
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
            .h(px(m::CONTROL_HEIGHT - 6.0))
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
                .tooltip(Tooltip::text(filemar_core::tf!("find.search_in_value", scope.label())))
                .on_click(
                    cx.listener(move |root, e: &ClickEvent, window, cx| root.open_scope_menu(scope, e, window, cx)),
                )
                .child(find::chevron(p.text_tertiary))
        };
        let field = div().flex_1().min_w_0().px(px(4.0)).child(input);
        // Search the subfolders too (on: highlighted); a toggle like the options in a browser's or editor's find box.
        let toggle_list = list.clone();
        let subfolders = div()
            .id("find_subfolders")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .mr(px(2.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .when(recursive, |d| d.bg(mix(p.content, p.accent, 0.25)))
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
            .tooltip(Tooltip::text(if recursive { t("find.subfolders_on") } else { t("find.subfolders_off") }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |_, _, _, cx| {
                toggle_list.update(cx, |l, cx| l.set_find_recursive(!recursive, cx));
            }))
            .child(find::subfolders(if recursive { p.accent } else { p.text_secondary }));
        let clear = (!text.is_empty()).then(|| {
            div()
                .id("find_clear")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .mr(px(2.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .tooltip(Tooltip::text(format!("{}  Esc", t("find.clear"))))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |_, _, _, cx| {
                    list.update(cx, |l, cx| l.clear_find(cx));
                }))
                .child(find::cross(p.text_secondary))
        });
        let frame = div()
            .id("find_box")
            .flex()
            .items_center()
            .w_full()
            .h(px(m::CONTROL_HEIGHT))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .bg(p.content)
            .border_1()
            .border_color(if focused { p.accent } else { p.divider })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, _, window, cx| {
                TextInput::focus(&root.find.input, window, cx);
            }))
            .child(scope_button)
            .child(field)
            .when(running, |d| d.child(spinner(p).mr(px(4.0))))
            .children(clear)
            .when(!saved, |d| d.child(subfolders));
        Some(frame.into_any_element())
    }

    /// The menu of the magnifier button: "Search in" this folder, subfolders or file contents, then the saved searches.
    fn open_scope_menu(&mut self, scope: Scope, e: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        let command_bar = self.command_bar_shown(cx);
        let mut entries = vec![MenuEntry::note(t("find.search_in"))];
        for s in [Scope::Folder, Scope::Subfolders, Scope::Contents] {
            let weak = weak.clone();
            entries.push(
                MenuEntry::item(s.label(), move |window, cx| {
                    let _ = weak.update(cx, |root, cx| root.focus_search(s, window, cx));
                })
                .checked(s == scope)
                .shortcut(match s {
                    Scope::Folder => super::filter_field::folder_scope_shortcut(command_bar, cx),
                    _ => Command::get(find::scope_command(s)).shortcut_label(cx),
                }),
            );
        }
        // The saved searches live next to the search: keep this one, open one, manage them.
        entries.push(MenuEntry::Separator);
        let new = Command::get(Cmd::NewSavedSearch);
        let run = weak.clone();
        entries.push(
            MenuEntry::item(new.text(), move |window, cx| {
                let _ = run.update(cx, |root, cx| root.run_command(Cmd::NewSavedSearch, window, cx));
            })
            .shortcut(new.shortcut_label(cx)),
        );
        let manage = weak.clone();
        entries.push(MenuEntry::item(t("find.manage_saved_searches"), move |window, cx| {
            let _ = manage.update(cx, |root, cx| {
                let section = Some(crate::prefs::SAVED_SEARCHES_SECTION);
                root.open_settings_at(crate::prefs::Page::Navigation, section, window, cx);
            });
        }));
        entries.extend(self.saved_search_menu(cx));
        let at = point(e.position().x - px(14.0), e.position().y + px(14.0));
        self.open_menu(entries, at, window, cx);
        if let Some((menu, _, _)) = &self.menu {
            menu.update(cx, |menu, _| menu.set_size(px(240.0), None));
        }
    }
}

/// A small spinning arc (a search is running); asks for frames only while shown.
fn spinner(p: &Palette) -> gpui::Div {
    let color = p.text_secondary;
    div().flex_none().size(px(14.0)).child(crate::anim::looping(
        div().size(px(14.0)),
        m::SPINNER_PERIOD,
        move |d, t| {
            d.child(pen::icon(14.0, color, move |pen| {
                pen.width = 1.6;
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
