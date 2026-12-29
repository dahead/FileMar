//! "Open with …" where the system has no dialog of its own (Linux, macOS): the applications that can open the file
//! (read on a worker), the default one first and selected; Up/Down choose, Enter or a double
//! click opens, Esc cancels.

use super::base::DialogEvent;
use crate::action_error::{Action, Cause};
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls;
use crate::widgets::{button, modal, primary_button};
use filemar_core::keys::Key;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_platform::{AppInfo, AppsFor};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::{metrics as m, mix};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_popup_menu::{Move, Rows, page_rows};
use std::path::PathBuf;

pub(crate) struct OpenWith {
    path: PathBuf,
    /// For a file on a server: hears saved changes of the opened copy.
    notify: Option<crate::remote_files::Notify>,
    apps: Option<Vec<AppInfo>>,
    selected: usize,
    /// The list's scroll position: Up / Down keep the selected application in view.
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<DialogEvent> for OpenWith {}

impl Focusable for OpenWith {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl OpenWith {
    pub(crate) fn new(path: PathBuf, notify: Option<crate::remote_files::Notify>, cx: &mut Context<Self>) -> Self {
        let launcher = filemar_platform::current().launcher();
        let file = path.clone();
        let work = move || {
            // A server's file is known by its name only.
            let mut apps = match crate::archive::local_path(&file) {
                Some(local) => launcher.apps_for(AppsFor::Local(&local)),
                None => launcher.apps_for(AppsFor::Named(file.file_name().unwrap_or_default())),
            };
            apps.sort_by_key(|a| (!a.is_default, a.name.to_lowercase()));
            apps
        };
        filemar_ui_base::worker::run(cx, "open-with", work, |this, apps, cx| {
            let Some(apps) = apps else { return };
            this.apps = Some(apps);
            cx.notify();
        });
        let scroll = ScrollHandle::new();
        OpenWith { path, notify, apps: None, selected: 0, scroll, focus: cx.focus_handle() }
    }

    /// Opens the file with application `index` (on a worker) and closes the dialog.
    fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(app) = self.apps.as_ref().and_then(|a| a.get(index)).cloned() else { return };
        let (platform, path, notify) = (filemar_platform::current(), self.path.clone(), self.notify.clone());
        let item = crate::archive::item_location(&path);
        filemar_ui_base::worker::spawn("open-with", move || {
            let opened = crate::remote_files::open_local(item.as_ref(), notify.as_ref())
                .map_err(Cause::from)
                .and_then(|local| Ok(platform.launcher().open_with(&local, Some(&app), None)?));
            if let Err(e) = opened {
                filemar_ui_base::notice::failure(Action::OpenWith { path, app: app.name }.failed(e));
            }
        });
        cx.emit(DialogEvent::Close);
    }

    fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mv) = Move::of_keystroke(&e.keystroke) {
            let page = page_rows(self.scroll.bounds().size.height, px(m::MENU_ITEM_HEIGHT));
            let rows = Rows::new(self.apps.as_ref().map_or(0, Vec::len), page);
            self.selected = rows.step(Some(self.selected), mv).unwrap_or(0);
            self.scroll.scroll_to_item(self.selected);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        match Key::of(&e.keystroke) {
            Some(Key::Enter) if !crate::widgets::focus::on_button(window) => self.open(self.selected, cx),
            Some(Key::Escape) => cx.emit(DialogEvent::Close),
            _ => return,
        }
        self.scroll.scroll_to_item(self.selected);
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for OpenWith {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let name = self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let body = match &self.apps {
            None => div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(controls::busy_indicator(80.0, p))
                .child(div().text_color(p.text_secondary).child(t("openwith.looking_applications"))),
            Some(apps) if apps.is_empty() => {
                div().text_color(p.text_secondary).child(t("common.no_application_file_type"))
            }
            Some(apps) => {
                let mut list = crate::widgets::scroll::scroll_y("apps", &self.scroll, p).max_h(px(320.0));
                for (i, app) in apps.iter().enumerate() {
                    let selected = i == self.selected;
                    let label = if app.is_default { tf!("common.default", app.name) } else { app.name.clone() };
                    list = list.child(
                        div()
                            .id(("app", i))
                            .flex()
                            .flex_none()
                            .items_center()
                            .h(px(m::MENU_ITEM_HEIGHT))
                            .px(px(10.0))
                            .rounded(px(p.control_radius()))
                            .when(selected, |d| d.bg(p.accent).text_color(p.on_accent()))
                            .when(!selected, |d| d.hover(|s| s.bg(mix(p.popup, p.text, 0.08))))
                            .child(label)
                            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                                this.selected = i;
                                if e.click_count() >= 2 {
                                    this.open(i, cx);
                                }
                                cx.notify();
                            })),
                    );
                }
                div().child(list)
            }
        };
        let ready = self.apps.as_ref().is_some_and(|a| !a.is_empty());
        let open = if ready {
            primary_button("open", t("common.open"), p)
                .on_click(cx.listener(|this, _, _, cx| this.open(this.selected, cx)))
        } else {
            crate::widgets::controls::disabled_button("open", t("common.open"), p)
        };
        modal::dialog_frame(m::DIALOG_WIDTH, p, cx)
            .id("open-with")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(controls::heading(tf!("openwith.title", name), m::FONT_HEADING, p).mb(px(8.0)))
            .child(body)
            .child(modal::button_row(
                [
                    open.into_any_element(),
                    button("cancel", t("common.cancel"), p)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Close)))
                        .into_any_element(),
                ],
                p,
            ))
    }
}
