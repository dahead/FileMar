//! What the switched-on computer shows ([`Desktop`]): a window with the projects, the files, the suggestions or the picture frames, above it
//! what the user works on, and below it the bar to change between them, to let the screen fill the picture (also
//! Alt+Enter) and to switch off. Left alone for a while it gives way to the screen saver.

use super::files::Files;
use super::frames::Frames;
use super::look::Look;
use super::projects::Projects;
use super::suggestions::Suggestions;
use super::{DARK, Extent, LIGHT, Visit, Wish};
use crate::clockwork;
use crate::current::badge;
use crate::editor::parts::{Symbol, button_over};
use crate::input::history_key;
use crate::model::{Project, ProjectId};
use crate::scout;
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_i18n::{t, tf, tr_mark};
use filemar_ui_base::color::{RgbaExt as _, hex_alpha};
use filemar_ui_base::keys::Pressed as _;
use filemar_view::view_host::ViewHost;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Render, Rgba, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};
use std::time::{Duration, Instant};

/// How long it stays on without being used.
const REST: Duration = Duration::from_secs(180);

/// The ground of a button of the bar under the pointer.
const HOVER: Rgba = hex_alpha(0xFFFFFF, 0.12);

const ESCAPE: &str = "escape";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Projects,
    Files,
    Suggestions,
    Frames,
}

impl Page {
    const ALL: [Page; 4] = [Page::Projects, Page::Files, Page::Suggestions, Page::Frames];

    /// Its name on the bar, where so many `suggestions` wait.
    fn label(self, suggestions: usize) -> String {
        match self {
            Page::Projects => t("office.pc_projects").to_owned(),
            Page::Files => t("office.pc_files").to_owned(),
            Page::Suggestions if suggestions == 0 => t("office.pc_suggestions").to_owned(),
            Page::Suggestions => tf!("office.pc_suggestions_count", suggestions),
            Page::Frames => t("office.pc_frames").to_owned(),
        }
    }
}

pub(super) struct Desktop {
    host: &'static dyn ViewHost,
    focus: FocusHandle,
    page: Page,
    look: Look,
    extent: Extent,
    projects: Entity<Projects>,
    files: Entity<Files>,
    suggestions: Entity<Suggestions>,
    frames: Entity<Frames>,
    wishes: Vec<Wish>,
    /// When the user last did something here.
    used: Instant,
    _files_wish: Subscription,
    /// Where the user wants to go from another page.
    _visits: [Subscription; 4],
}

impl Desktop {
    pub(super) fn new(host: &'static dyn ViewHost, window: &mut Window, cx: &mut Context<Self>) -> Desktop {
        let focus = cx.focus_handle();
        let files = cx.new(|cx| Files::new(host, focus.clone(), cx));
        let files_wish = cx
            .subscribe_in(&files, window, |this: &mut Self, _, wish: &Wish, window, _| this.ask(wish.clone(), window));
        let suggestions = cx.new(|_| Suggestions::new(host));
        let projects = cx.new(|_| Projects::new(host, focus.clone()));
        let frames = cx.new(|cx| Frames::new(host, cx));
        let visits = [
            cx.subscribe_in(&files, window, |this: &mut Self, _, visit: &Visit, window, cx| {
                this.visit(visit.clone(), window, cx);
            }),
            cx.subscribe_in(&frames, window, |this: &mut Self, _, visit: &Visit, window, cx| {
                this.visit(visit.clone(), window, cx);
            }),
            cx.subscribe_in(&suggestions, window, |this: &mut Self, _, visit: &Visit, window, cx| {
                this.visit(visit.clone(), window, cx);
            }),
            cx.subscribe_in(&projects, window, |this: &mut Self, _, visit: &Visit, window, cx| {
                this.visit(visit.clone(), window, cx);
            }),
        ];
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(rest) = this.update(cx, |this, _| REST.saturating_sub(this.used.elapsed())) {
                if rest.is_zero() {
                    let _ = this.update_in(cx, |this, window, _| this.ask(Wish::Sleep, window));
                    break;
                }
                cx.background_executor().timer(rest).await;
            }
        })
        .detach();
        Desktop {
            host,
            focus,
            page: Page::Files,
            look: Look::Light,
            extent: Extent::default(),
            projects,
            files,
            suggestions,
            frames,
            wishes: Vec::new(),
            used: Instant::now(),
            _files_wish: files_wish,
            _visits: visits,
        }
    }

    pub(super) fn visit(&mut self, visit: Visit, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.show(visit, cx);
    }

    /// Shows what the user comes for.
    pub(super) fn show(&mut self, visit: Visit, cx: &mut Context<Self>) {
        self.used = Instant::now();
        match visit {
            Visit::Look => {}
            Visit::Files | Visit::File(_) | Visit::Place(_) | Visit::Picture(_) => self.page = Page::Files,
            Visit::Frames => self.page = Page::Frames,
        }
        self.files.update(cx, |files, cx| files.visit(visit, cx));
        cx.notify();
    }

    pub(super) fn look(&self) -> Look {
        self.look
    }

    pub(super) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.look = look;
        self.projects.update(cx, |projects, cx| projects.set_look(look, cx));
        self.files.update(cx, |files, cx| files.set_look(look, cx));
        self.suggestions.update(cx, |suggestions, cx| suggestions.set_look(look, cx));
        self.frames.update(cx, |frames, cx| frames.set_look(look, cx));
        cx.notify();
    }

    pub(super) fn extent(&self) -> Extent {
        self.extent
    }

    pub(super) fn set_extent(&mut self, extent: Extent, cx: &mut Context<Self>) {
        self.extent = extent;
        cx.notify();
    }

    pub(super) fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    /// The current project, while its files are to be seen.
    pub(super) fn shown_project(&self, cx: &App) -> Option<ProjectId> {
        match self.page {
            Page::Files => self.files.read(cx).shown_project(cx).map(Project::id),
            Page::Projects | Page::Suggestions | Page::Frames => None,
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
            Some(KeyboardShortcut {
                key: Key::Enter,
                modifiers: Modifiers { ctrl: false, alt: true, shift: false },
            }) => {
                self.ask(Wish::SwitchExtent, window);
                true
            }
            Some(shortcut) if shortcut.modifiers.ctrl || shortcut.modifiers.alt => {
                history_key(self.host, shortcut, window, cx)
            }
            _ => match self.page {
                Page::Projects => self.projects.update(cx, |projects, cx| projects.key(event, window, cx)),
                Page::Files => self.files.update(cx, |files, cx| files.key(event, window, cx)),
                Page::Suggestions | Page::Frames => false,
            },
        };
        if !used && event.keystroke.key == ESCAPE {
            self.ask(Wish::Leave, window);
        } else if !used {
            return;
        }
        cx.stop_propagation();
    }

    /// What the user works on, above every page.
    fn title(cx: &App) -> impl IntoElement + use<> {
        const HEIGHT: f32 = 32.0;
        let badge = badge(cx);
        let ink = badge.color.text_on();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.0))
            .h(px(HEIGHT))
            .px(px(12.0))
            .bg(badge.color)
            .text_color(ink)
            .text_size(px(16.0))
            .font_weight(FontWeight::BOLD)
            .child(div().min_w_0().truncate().child(badge.name))
            .children(badge.favorite.then(|| Symbol::Favorite.element(ink)))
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
        let extent = cx.listener(|this: &mut Self, _, window, cx| {
            // The click is not one that leads closer.
            cx.stop_propagation();
            this.ask(Wish::SwitchExtent, window);
        });
        let extent_label = t(match self.extent {
            Extent::InRoom => tr_mark!("office.pc_full_screen"),
            Extent::Full(_) => tr_mark!("office.pc_leave_full_screen"),
        });
        let extent = button_over("extent", HOVER, extent).px(px(14.0)).h(px(28.0)).child(extent_label);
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
            .child(extent)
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
        let page = match self.page {
            Page::Projects => self.projects.clone().into_any_element(),
            Page::Files => self.files.clone().into_any_element(),
            Page::Suggestions => self.suggestions.clone().into_any_element(),
            Page::Frames => self.frames.clone().into_any_element(),
        };
        let page = div()
            .flex_1()
            .min_h_0()
            .m(px(6.0))
            .mb_0()
            .rounded(px(6.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(self.look.colors().page)
            .text_color(self.look.colors().inks.ink)
            .child(Self::title(cx))
            .child(div().flex_1().min_h_0().child(page));
        screen.child(page).child(self.bar(cx))
    }
}
