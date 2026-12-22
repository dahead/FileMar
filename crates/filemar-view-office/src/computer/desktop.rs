//! What the switched-on computer shows ([`Desktop`]): after a short start a window with the files, the suggestions or the settings, and
//! below it the bar to change between them and to switch off. Left alone for a while it switches itself off.

use super::files::Files;
use super::suggestions::Suggestions;
use super::{DARK, LIGHT, PALE, Visit, Wish, settings};
use crate::clockwork;
use crate::editor::parts::button_over;
use crate::input::history_key;
use crate::model::{Project, ProjectId};
use crate::scout;
use filemar_core::keys::{Key, KeyboardShortcut};
use filemar_i18n::{t, tf};
use filemar_ui_base::anim::Motion;
use filemar_ui_base::color::{hex, hex_alpha};
use filemar_ui_base::keys::Pressed as _;
use filemar_view::view_host::ViewHost;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Render, Rgba, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};
use std::time::{Duration, Instant};

/// How long it takes to start.
const START: Duration = Duration::from_millis(1150);
/// How long it stays on without being used.
const REST: Duration = Duration::from_secs(180);

/// The ground of a button of the bar under the pointer.
const HOVER: Rgba = hex_alpha(0xFFFFFF, 0.12);

const ESCAPE: &str = "escape";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Files,
    Suggestions,
    Settings,
}

impl Page {
    const ALL: [Page; 3] = [Page::Files, Page::Suggestions, Page::Settings];

    /// Its name on the bar, where so many `suggestions` wait.
    fn label(self, suggestions: usize) -> String {
        match self {
            Page::Files => t("office.pc_files").to_owned(),
            Page::Suggestions if suggestions == 0 => t("office.pc_suggestions").to_owned(),
            Page::Suggestions => tf!("office.pc_suggestions_count", suggestions),
            Page::Settings => t("office.pc_settings").to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Starting,
    Ready,
}

pub(super) struct Desktop {
    host: &'static dyn ViewHost,
    focus: FocusHandle,
    stage: Stage,
    page: Page,
    files: Entity<Files>,
    suggestions: Entity<Suggestions>,
    wishes: Vec<Wish>,
    /// When the user last did something here.
    used: Instant,
    _files_wish: Subscription,
    _suggestions_visit: Subscription,
}

impl Desktop {
    pub(super) fn new(
        host: &'static dyn ViewHost,
        motion: Motion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Desktop {
        let focus = cx.focus_handle();
        let files = cx.new(|cx| Files::new(host, focus.clone(), cx));
        let files_wish = cx
            .subscribe_in(&files, window, |this: &mut Self, _, wish: &Wish, window, _| this.ask(wish.clone(), window));
        let suggestions = cx.new(|_| Suggestions::new(host));
        let suggestions_visit =
            cx.subscribe_in(&suggestions, window, |this: &mut Self, _, visit: &Visit, window, cx| {
                this.visit(visit.clone(), window, cx);
            });
        let stage = if motion.transitions_off() { Stage::Ready } else { Stage::Starting };
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(START).await;
            let _ = this.update(cx, |this, cx| {
                this.stage = Stage::Ready;
                cx.notify();
            });
            while let Ok(rest) = this.update(cx, |this, _| REST.saturating_sub(this.used.elapsed())) {
                if rest.is_zero() {
                    let _ = this.update_in(cx, |this, window, _| this.ask(Wish::SwitchOff, window));
                    break;
                }
                cx.background_executor().timer(rest).await;
            }
        })
        .detach();
        Desktop {
            host,
            focus,
            stage,
            page: Page::Files,
            files,
            suggestions,
            wishes: Vec::new(),
            used: Instant::now(),
            _files_wish: files_wish,
            _suggestions_visit: suggestions_visit,
        }
    }

    pub(super) fn visit(&mut self, visit: Visit, window: &mut Window, cx: &mut Context<Self>) {
        self.used = Instant::now();
        window.focus(&self.focus, cx);
        match visit {
            Visit::Look => {}
            Visit::Project(_) | Visit::File(..) | Visit::Place(_) => self.page = Page::Files,
        }
        self.files.update(cx, |files, cx| files.visit(visit, cx));
        cx.notify();
    }

    pub(super) fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    /// The project whose files are to be seen.
    pub(super) fn shown_project(&self, cx: &App) -> Option<ProjectId> {
        match (self.stage, self.page) {
            (Stage::Ready, Page::Files) => self.files.read(cx).shown_project(cx).map(Project::id),
            (Stage::Starting, _) | (Stage::Ready, Page::Suggestions | Page::Settings) => None,
        }
    }

    pub(super) fn has_wishes(&self) -> bool {
        !self.wishes.is_empty()
    }

    pub(super) fn take_wishes(&mut self) -> Vec<Wish> {
        std::mem::take(&mut self.wishes)
    }

    fn ask(&mut self, wish: Wish, window: &mut Window) {
        self.wishes.push(wish);
        window.refresh();
    }

    /// The keys of the computer itself; a field that is written in has its own.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.used = Instant::now();
        if !self.focus.is_focused(window) {
            return;
        }
        let shortcut = KeyboardShortcut::of(&event.keystroke);
        let used = match shortcut {
            Some(KeyboardShortcut { key: Key::Enter, .. }) if clockwork::timer(cx).asks() => {
                clockwork::work_on(cx);
                true
            }
            Some(shortcut) if shortcut.modifiers.ctrl || shortcut.modifiers.alt => {
                history_key(self.host, shortcut, window, cx)
            }
            _ => match self.page {
                Page::Files => self.files.update(cx, |files, cx| files.key(event, window, cx)),
                Page::Suggestions | Page::Settings => false,
            },
        };
        if !used && event.keystroke.key == ESCAPE {
            self.ask(Wish::Leave, window);
        } else if !used {
            return;
        }
        cx.stop_propagation();
    }

    fn bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let suggestions = scout::suggestions(self.host, cx).len();
        let pages = Page::ALL.into_iter().enumerate().map(|(index, page)| {
            let show = cx.listener(move |this: &mut Self, _, _, cx| {
                this.page = page;
                this.suggestions.update(cx, |suggestions, _| suggestions.open());
                cx.notify();
            });
            let ground = hex_alpha(0xFFFFFF, if self.page == page { 0.2 } else { 0.0 });
            button_over(("page", index), HOVER, show).px(px(14.0)).h(px(28.0)).bg(ground).child(page.label(suggestions))
        });
        let off = cx.listener(|this: &mut Self, _, window, cx| {
            // The click is not one that leads closer.
            cx.stop_propagation();
            this.ask(Wish::SwitchOff, window);
        });
        let off = button_over("switch-off", HOVER, off).px(px(14.0)).h(px(28.0)).child(t("office.pc_switch_off"));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .h(px(36.0))
            .text_color(LIGHT)
            .children(pages)
            .child(div().flex_1())
            .child(off)
    }
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = div()
            .id("computer")
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.has_keys(window, cx) {
                        window.focus(&this.focus, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, _, _, _| this.used = Instant::now()))
            .on_click(cx.listener(|this, _, window, _| this.ask(Wish::Approach, window)))
            .flex()
            .flex_col()
            .bg(DARK)
            .text_size(px(13.5));
        // What is dragged is let go over the view, which knows the project it is clipped to.
        let screen = if cx.has_active_drag() { screen } else { screen.occlude() };
        if self.stage == Stage::Starting {
            return screen
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .text_color(PALE)
                .child(div().text_size(px(26.0)).text_color(LIGHT).child("filemar OS"))
                .child(t("office.pc_starting"));
        }
        let page = match self.page {
            Page::Files => self.files.clone().into_any_element(),
            Page::Suggestions => self.suggestions.clone().into_any_element(),
            Page::Settings => settings::page(self.host, cx).into_any_element(),
        };
        let page = div()
            .flex_1()
            .min_h_0()
            .m(px(6.0))
            .mb_0()
            .rounded(px(6.0))
            .overflow_hidden()
            .bg(hex(0xF6F6F4))
            .text_color(hex(0x23262B))
            .child(page);
        screen.child(page).child(self.bar(cx))
    }
}
