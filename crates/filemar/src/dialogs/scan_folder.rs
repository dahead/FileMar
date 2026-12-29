//! "Scan folder…": what a scan of a folder with everything below it reads ahead – the thumbnails, at one of the
//! sizes thumbnail caches keep, and the tags for the tag index – before it starts as a job. The dialog only makes the
//! [`FolderScan`]; whoever opened it starts the job.

use crate::app_state::settings_store::SettingsStore;
use crate::widgets::{self, controls, modal};
use filemar_core::folder_scan::{FolderScan, ScanParts, ThumbSize};
use filemar_core::keys::Key;
use filemar_fs::listing::Hidden;
use filemar_fs::path::LocalPath;
use filemar_i18n::t;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

#[derive(Clone)]
pub(crate) enum ScanFolderEvent {
    Cancel,
    Start(FolderScan),
}

pub(crate) struct ScanFolder {
    root: LocalPath,
    thumbnails: bool,
    size: ThumbSize,
    tags: bool,
    hidden: Hidden,
    focus: FocusHandle,
}

impl EventEmitter<ScanFolderEvent> for ScanFolder {}

impl Focusable for ScanFolder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ScanFolder {
    /// A scan of `root` with both parts chosen; `size`: the size the list it was started from shows thumbnails
    /// at. Hidden items take part when `hidden` says so.
    pub(crate) fn new(root: LocalPath, size: ThumbSize, hidden: Hidden, cx: &mut Context<Self>) -> Self {
        Self { root, thumbnails: true, size, tags: true, hidden, focus: cx.focus_handle() }
    }

    /// The scan as chosen; `None` while nothing is chosen to read.
    fn scan(&self) -> Option<FolderScan> {
        let parts = ScanParts { thumbnails: self.thumbnails.then_some(self.size), tags: self.tags };
        (!parts.is_empty()).then(|| FolderScan { root: self.root.clone(), parts, hidden: self.hidden })
    }

    fn start(&self, cx: &mut Context<Self>) {
        if let Some(scan) = self.scan() {
            cx.emit(ScanFolderEvent::Start(scan));
        }
    }
}

impl Render for ScanFolder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let folder = div()
            .text_color(p.text_secondary)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(self.root.as_path().to_string_lossy().into_owned());
        let thumbnails = widgets::checkbox("scan_thumbnails", self.thumbnails, t("scan.thumbnails"), p).on_click(
            cx.listener(|this, _, _, cx| {
                this.thumbnails = !this.thumbnails;
                cx.notify();
            }),
        );
        let dialog = cx.entity().downgrade();
        let sizes = controls::radio_group("scan_size", self.size, p, move |size, _, cx| {
            let _ = dialog.update(cx, |this, cx| {
                this.size = size;
                cx.notify();
            });
        });
        let sizes =
            div().flex().items_center().gap(px(m::SETTINGS_SPACE_M)).pl(px(26.0)).child(t("scan.size")).child(sizes);
        let tags =
            widgets::checkbox("scan_tags", self.tags, t("scan.tags"), p).on_click(cx.listener(|this, _, _, cx| {
                this.tags = !this.tags;
                cx.notify();
            }));
        let cancel = widgets::button("scan_cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ScanFolderEvent::Cancel)));
        let start = match self.scan() {
            Some(_) => widgets::primary_button("scan_start", t("scan.start"), p)
                .on_click(cx.listener(|this, _, _, cx| this.start(cx))),
            None => controls::disabled_button("scan_start", t("scan.start"), p),
        };
        let mut parts = div().flex().flex_col().mt(px(12.0)).gap(px(m::SETTINGS_SPACE_S)).child(thumbnails);
        if self.thumbnails {
            parts = parts.child(sizes);
        }
        modal::dialog_frame(m::CONFIRM_WIDTH + 60.0, p, cx)
            .id("scan_folder")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| match Key::of(&e.keystroke) {
                Some(Key::Escape) => {
                    cx.stop_propagation();
                    cx.emit(ScanFolderEvent::Cancel);
                }
                Some(Key::Enter) => {
                    cx.stop_propagation();
                    this.start(cx);
                }
                _ => {}
            }))
            .child(controls::heading(t("scan.title"), m::FONT_HEADING, p))
            .child(folder)
            .child(parts.child(tags))
            .child(controls::help_text(t("scan.help"), p).mt(px(12.0)))
            .child(modal::button_row([cancel.into_any_element(), start.into_any_element()], p))
    }
}
