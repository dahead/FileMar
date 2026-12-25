//! The preview pane right of the file list (Alt+P): name and caption of the focused item above its preview. It fills
//! the top of the window's right column, which holds its width and, below it, the pinned shelf. With the setting
//! `pane_system_previews` the system's preview handlers show the types they handle (Windows, macOS: PDF, Office, mail)
//! in a native window over the pane; that window hides while something of filemar's covers the pane (quick look,
//! dialogs, menus, the command palette), since a native window would stay on top of it. The pane takes the keyboard by
//! Tab or F6 only (a click leaves it with the list); while it has it, an accent frame shows that, and the arrow keys,
//! Page Up/Down, Home and End move through the preview ([`ScrollKey`]).

use super::load::PreviewSource;
use super::model::{HasPreview, Preview};
use super::native::NativeSlot;
use super::scroll::ScrollKey;
use crate::app_state::settings_store::SettingsStore;
use filemar_core::zoom::ZoomStep;
use filemar_fs::path::Item;
use filemar_i18n::t;
use filemar_ui_base::surface::{Ground, Role, Surfaced as _};
use filemar_ui_base::theme::{self, metrics as m};
use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};

pub(crate) struct PreviewPane {
    preview: Preview,
    /// The system's preview host, attached while the setting `pane_system_previews` is on.
    native: Option<NativeSlot>,
    /// Something of filemar's lies over the pane: the native preview hides.
    covered: bool,
    /// The pane's keyboard focus (given by the window's focus cycle).
    focus: FocusHandle,
}

impl HasPreview for PreviewPane {
    fn preview(&mut self) -> &mut Preview {
        &mut self.preview
    }
}

impl PreviewPane {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let settings = SettingsStore::read(cx);
        let source = PreviewSource::system_if(settings.layout.pane_system_previews);
        PreviewPane { preview: Preview::new(source, cx), native: None, covered: false, focus: cx.focus_handle() }
    }

    /// The pane's keyboard focus.
    pub(crate) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// A key while the pane has the keyboard: a move through the preview stays here; anything else, and a move
    /// that cannot go anywhere, goes on to the window.
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = ScrollKey::of(&e.keystroke)
            && self.preview.scroll(key)
        {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Whether something of filemar's lies over the pane (the native preview hides meanwhile).
    pub(crate) fn set_covered(&mut self, covered: bool, cx: &mut Context<Self>) {
        if self.covered != covered {
            self.covered = covered;
            cx.notify();
        }
    }

    /// Follows the setting `pane_system_previews`: attaches or drops the host and reloads the item when it changed.
    fn sync_native(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = SettingsStore::read(cx).layout.pane_system_previews;
        self.preview.set_source(PreviewSource::system_if(on));
        if !on {
            self.native = None;
        } else if self.native.is_none() {
            self.native = NativeSlot::attach(window, cx);
        }
    }

    /// Shows `target` – the list's focused item; loads it on the worker when it changed.
    pub(crate) fn set_target(&mut self, target: Option<Item>, cx: &mut Context<Self>) {
        if self.preview.set_target(target) {
            cx.notify();
        }
    }

    /// Frees the shown preview (the pane is being hidden).
    pub(crate) fn clear(&mut self, window: &mut Window) {
        self.preview.clear(window);
        self.native = None;
    }

    /// One zoom step of the text (Ctrl+mouse wheel over the pane); saved in the settings.
    fn zoom(&mut self, step: ZoomStep, cx: &mut Context<Self>) {
        SettingsStore::change_if(cx, |s| match filemar_core::zoom::pane_step(s.layout.preview_zoom.get(), step) {
            Some(zoom) => {
                s.layout.preview_zoom = zoom.into();
                true
            }
            None => false,
        });
        cx.notify();
    }
}

impl Render for PreviewPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_native(window, cx);
        let p = theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let zoom = SettingsStore::read(cx).layout.preview_zoom.get();
        self.preview.set_zoom(zoom);
        // Images zoom themselves (Ctrl+wheel over the image); a system preview draws itself.
        let zoomable = self.preview.zoomable();
        let name = self.preview.target().map(|path| filemar_ui_base::format::path_title(path).into_owned());
        let caption = self.preview.caption();
        let body = self.preview.body(t("preview.select_file_preview"), p, window, cx);
        if let Some(native) = self.native.as_mut() {
            native.place(&mut self.preview, !self.covered, window);
        }
        let focused = self.focus.is_focused(window);
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .surface(Role::Panel(Ground::Content), p)
            .text_color(p.text)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px(px(12.0))
                    .py(px(10.0))
                    .when_some(name, |d, name| {
                        d.child(
                            div()
                                .text_size(px((m::FONT_BODY + 2.0) * zoom))
                                .whitespace_nowrap()
                                .text_ellipsis_middle()
                                .child(name),
                        )
                    })
                    .when_some(caption, |d, caption_text| {
                        let caption = div().text_size(px(m::FONT_SMALL * zoom)).text_color(p.text_secondary);
                        d.child(caption.child(caption_text))
                    })
                    .child(div().flex_1().min_h_0().mt(px(6.0)).child(body)),
            )
            .when(zoomable, |d| {
                let pane = cx.weak_entity();
                d.child(crate::widgets::wheel_zoom::ctrl_wheel(move |step, _, cx| {
                    let _ = pane.update(cx, |pane, cx| pane.zoom(step, cx));
                }))
            })
            // The frame of the pane that has the keyboard, over the preview.
            .when(focused, |d| d.child(div().absolute().inset_0().border_2().border_color(p.accent)))
    }
}
