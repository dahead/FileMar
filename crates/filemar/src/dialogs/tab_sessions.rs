//! Tabs → Tab sessions: save the window's tabs under a name (groups, views, history and shells included) and open
//! a saved session in a new window, add it to this window or replace this window's tabs with it; update, rename and
//! delete sessions (deleting can be undone while the dialog is open). The sessions live in the `SessionStore`; the
//! window carries out the [`SessionAction`]s.

use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{self, link, small_button};
use crate::widgets::dropdown::{DropdownSlot, menu_button};
use crate::widgets::{InputEvent, TextInput, Tooltip, button, modal, primary_button, text_field};
use filemar_core::keys::Key;
use filemar_core::session::{SavedTabSession, SessionName, TabSessionId};
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::ScrollHandle;
use gpui::{
    App, AppContext as _, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use gpui_popup_menu::MenuItem;

/// How a saved session is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenMode {
    NewWindow,
    /// Its tabs are added at the end of this window.
    Add,
    /// This window's tabs are closed (they can be reopened) and the session's tabs take their place; the window
    /// asks first when that closes pinned tabs or ends running shells.
    Replace,
}

/// A session being renamed in its row.
struct Renaming {
    session: TabSessionId,
    field: Entity<TextInput>,
    _sub: Subscription,
}

/// Where "Replace tabs" stands when it would close pinned tabs or end running shells.
enum ReplaceCheck {
    NotAsked,
    /// The row of `session` asks `question`.
    Asked {
        session: TabSessionId,
        question: String,
    },
    /// The user said yes for this session.
    Confirmed(TabSessionId),
}

/// What the dialog asks the window to do.
#[derive(Clone, Debug)]
pub(crate) enum SessionAction {
    /// Save the window's tabs under this name (a session with the same name is replaced).
    Save(SessionName),
    Open(TabSessionId, OpenMode),
    /// Save the window's tabs into this session.
    Update(TabSessionId),
    Rename(TabSessionId, SessionName),
    Delete(TabSessionId),
    /// Put a deleted session back.
    Restore(SavedTabSession),
    Close,
}

/// The drop-downs of the sessions dialog: a session's "…" menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionMenu {
    More(TabSessionId),
}

impl From<SessionMenu> for gpui::ElementId {
    fn from(menu: SessionMenu) -> Self {
        match menu {
            SessionMenu::More(id) => gpui::ElementId::Name(format!("session-{id}").into()),
        }
    }
}

pub(crate) struct TabSessions {
    name: Entity<TextInput>,
    renaming: Option<Renaming>,
    /// The last deleted session (offered for undo).
    deleted: Option<SavedTabSession>,
    tab_count: usize,
    replace: ReplaceCheck,
    menus: DropdownSlot<SessionMenu>,
    focus: FocusHandle,
    /// The scroll area of the saved sessions.
    scroll: ScrollHandle,
    _sub: Subscription,
}

impl EventEmitter<SessionAction> for TabSessions {}

impl Focusable for TabSessions {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.read(cx).focus_handle(cx)
    }
}

impl TabSessions {
    /// `tab_count`: tabs of the window (the save line names it).
    pub(crate) fn new(tab_count: usize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| {
            TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(t("sessions.e_g_project_x"))
        });
        let sub = cx.subscribe(&name, |this, _, e: &InputEvent, cx| match e {
            InputEvent::Submit => this.save(cx),
            InputEvent::Cancel => cx.emit(SessionAction::Close),
            _ => cx.notify(),
        });
        TabSessions {
            name,
            renaming: None,
            deleted: None,
            tab_count,
            replace: ReplaceCheck::NotAsked,
            menus: DropdownSlot::default(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _sub: sub,
        }
    }

    /// Remembers a session the window deleted (for Undo).
    pub(crate) fn set_deleted(&mut self, session: Option<SavedTabSession>) {
        self.deleted = session;
    }

    /// "Replace tabs" of session `id` would close pinned tabs or end shells: the row asks `question` first.
    pub(crate) fn ask_replace(&mut self, id: TabSessionId, question: String) {
        self.replace = ReplaceCheck::Asked { session: id, question };
    }

    /// Whether the user said yes to the question "Replace tabs" of session `id` asked.
    pub(crate) fn replace_confirmed(&self, id: TabSessionId) -> bool {
        matches!(self.replace, ReplaceCheck::Confirmed(session) if session == id)
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(name) = SessionName::parse(self.name.read(cx).text()) else { return };
        self.name.update(cx, |i, cx| i.set_text("", cx));
        cx.emit(SessionAction::Save(name));
        cx.notify();
    }

    fn start_rename(&mut self, id: TabSessionId, current: String, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()));
        field.update(cx, |f, cx| {
            f.set_text(current, cx);
            f.select_all(cx);
        });
        let focus = field.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        let sub = cx.subscribe(&field, move |this, field, e: &InputEvent, cx| match e {
            InputEvent::Submit | InputEvent::Blur => {
                let name = SessionName::parse(field.read(cx).text());
                if this.renaming.take().is_some()
                    && let Some(name) = name
                {
                    cx.emit(SessionAction::Rename(id, name));
                }
                cx.notify();
            }
            InputEvent::Cancel => {
                this.renaming = None;
                cx.notify();
            }
            _ => {}
        });
        self.renaming = Some(Renaming { session: id, field, _sub: sub });
        cx.notify();
    }

    fn row(
        &self,
        i: usize,
        session: &SavedTabSession,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = session.id;
        if let Some(renaming) = self.renaming.as_ref().filter(|r| r.session == id) {
            return div().py(px(4.0)).child(text_field(&renaming.field, p, window, cx).w(px(240.0)));
        }
        let mut date = String::new();
        filemar_ui_base::format::date(session.saved, &mut date);
        let n = session.strip.tabs.len();
        let tabs = filemar_i18n::tn!("common.x_tabs", n);
        let entity = cx.entity();
        let name = session.name.to_string();
        let more = menu_button(
            &self.menus.view(),
            SessionMenu::More(id),
            small_button(("more", i), "…", true, p),
            |this: &mut Self| &mut this.menus,
            move |_| {
                let (e1, e2, e3, name) = (entity.clone(), entity.clone(), entity.clone(), name.clone());
                vec![
                    MenuItem::new(t("sessions.save_current_tabs_here"), move |_, cx| {
                        e1.update(cx, |_, cx| cx.emit(SessionAction::Update(id)))
                    })
                    .into(),
                    MenuItem::new(t("common.rename"), move |window, cx| {
                        e2.update(cx, |this, cx| this.start_rename(id, name.clone(), window, cx))
                    })
                    .into(),
                    MenuItem::new(t("common.delete"), move |_, cx| {
                        e3.update(cx, |_, cx| cx.emit(SessionAction::Delete(id)))
                    })
                    .into(),
                ]
            },
            cx,
        );
        let emit = |action: fn(TabSessionId) -> SessionAction| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                this.replace = ReplaceCheck::NotAsked;
                cx.emit(action(id))
            })
        };
        let question = match &self.replace {
            ReplaceCheck::Asked { session, question } if *session == id => Some(question.clone()),
            ReplaceCheck::Asked { .. } | ReplaceCheck::NotAsked | ReplaceCheck::Confirmed(_) => None,
        };
        let row = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.divider)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(10.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(session.name.to_string()))
                    .child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(tf!(
                        "sessions.saved",
                        tabs,
                        date
                    ))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        primary_button(("open", i), t("common.open_new_window"), p)
                            .on_click(emit(|i| SessionAction::Open(i, OpenMode::NewWindow))),
                    )
                    .child(
                        button(("add", i), t("sessions.add_window"), p)
                            .on_click(emit(|i| SessionAction::Open(i, OpenMode::Add))),
                    )
                    .child(
                        button(("replace", i), t("sessions.replace_tabs"), p)
                            .tooltip(Tooltip::text(t("sessions.closes_windows_tabs_they")))
                            .on_click(emit(|i| SessionAction::Open(i, OpenMode::Replace))),
                    )
                    .child(more),
            );
        let Some(question) = question else { return row };
        row.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().text_color(Tone::Warning.color(p)).child(question))
                .child(primary_button(("replace-yes", i), t("sessions.replace_tabs"), p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.replace = ReplaceCheck::Confirmed(id);
                        cx.emit(SessionAction::Open(id, OpenMode::Replace))
                    },
                )))
                .child(button(("replace-no", i), t("common.cancel"), p).on_click(cx.listener(|this, _, _, cx| {
                    this.replace = ReplaceCheck::NotAsked;
                    cx.notify();
                }))),
        )
    }
}

impl Render for TabSessions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let sessions = SessionStore::read(cx).tab_sessions.clone();
        let typed = SessionName::parse(self.name.read(cx).text());
        let can_save = typed.is_some();
        let save = if can_save {
            primary_button("save", t("common.save"), p).on_click(cx.listener(|this, _, _, cx| this.save(cx)))
        } else {
            crate::widgets::controls::disabled_button("save", t("common.save"), p)
        };
        let mut frame = modal::dialog_frame(m::DIALOG_WIDTH + 160.0, p, cx)
            .id("tab-sessions")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
                    cx.stop_propagation();
                    cx.emit(SessionAction::Close);
                }
            }))
            .child(controls::heading(t("sessions.tab_sessions"), m::FONT_HEADING, p).mb(px(8.0)))
            .child(div().mb(px(4.0)).child(tf!("sessions.save_tabs_window", self.tab_count)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(text_field(&self.name, p, window, cx).flex_1())
                    .child(save),
            );
        if typed.is_some_and(|t| sessions.iter().any(|s| s.name == t)) {
            frame = frame.child(
                div()
                    .text_size(px(m::FONT_SMALL))
                    .text_color(Tone::Warning.color(p))
                    .child(t("sessions.session_name_exists_will")),
            );
        }
        let mut list = crate::widgets::scroll::scroll_y("sessions", &self.scroll, p).mt(px(12.0)).max_h(px(360.0));
        if sessions.is_empty() {
            list = list.child(div().text_color(p.text_secondary).child(t("sessions.no_saved_tab_sessions")));
        }
        for (i, session) in sessions.iter().enumerate() {
            list = list.child(self.row(i, session, p, window, cx));
        }
        frame = frame.child(list);
        if let Some(deleted) = &self.deleted {
            let session = deleted.clone();
            frame = frame.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .mt(px(6.0))
                    .child(div().text_color(p.text_secondary).child(tf!("common.deleted", deleted.name)))
                    .child(link("undo", t("common.undo"), p).on_click(cx.listener(move |this, _, _, cx| {
                        this.deleted = None;
                        cx.emit(SessionAction::Restore(session.clone()));
                    }))),
            );
        }
        frame.child(modal::button_row(
            [button("close", t("common.close"), p)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(SessionAction::Close)))
                .into_any_element()],
            p,
        ))
    }
}
