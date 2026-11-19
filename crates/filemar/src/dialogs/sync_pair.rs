//! The "Sync pair" dialog (new or edited rsync pair): name, local folder (with the system's folder picker), remote
//! (`user@host:/path` over ssh, or another local folder), direction, `--delete` with a warning of what it deletes
//! on the target, exclude patterns (one per line), and "Preview": a dry run on a worker that counts the files to send and to
//! delete. Save stores the pair; the dialog checks the input while typing and names what is missing.

use super::spawn_worker;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::cloud::rsync::{Direction, DryRun, SyncPair};
use filemar_core::i18n::t;
use filemar_core::tr_mark;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};

/// Lines of the exclude field shown without scrolling.
const EXCLUDE_ROWS: usize = 4;

pub enum SyncPairEvent {
    Cancel,
    Save(SyncPair),
}

/// The preview's state.
enum Preview {
    None,
    /// The dry run with this number runs (a newer one replaces it: its result is not shown).
    Running(u64),
    Done(Result<DryRun, String>),
}

pub struct SyncPairDialog {
    /// The pair's id (kept when editing, new for a new pair).
    id: String,
    name: Entity<TextInput>,
    local: Entity<TextInput>,
    remote: Entity<TextInput>,
    excludes: Entity<TextInput>,
    direction: Direction,
    delete: bool,
    preview: Preview,
    /// Number of the last dry run started.
    runs: u64,
    editing: bool,
}

impl EventEmitter<SyncPairEvent> for SyncPairDialog {}

impl Focusable for SyncPairDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let field = if self.local.read(cx).text().is_empty() { &self.local } else { &self.remote };
        field.read(cx).focus_handle(cx)
    }
}

impl SyncPairDialog {
    /// Filled with `pair`; `editing` says whether it is stored already (the title and Save's text follow).
    pub fn new(pair: SyncPair, editing: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // `rows` above 1: a multi-line field, where Enter starts a line and Ctrl+Enter saves.
        let field = |text: &str, placeholder: &str, rows: usize, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            let input = cx.new(|cx| {
                let input = TextInput::new(window, cx).with_placeholder(placeholder);
                if rows > 1 { input.multiline(rows) } else { input }
            });
            input.update(cx, |i, cx| i.set_text(text, cx));
            cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
                InputEvent::Submit => this.save(cx),
                InputEvent::Cancel => cx.emit(SyncPairEvent::Cancel),
                InputEvent::Changed => {
                    this.preview = Preview::None;
                    cx.notify();
                }
                _ => {}
            })
            .detach();
            input
        };
        let excludes = pair.excludes.join("\n");
        let example_local =
            if Shared::get(cx).platform.capabilities().drive_letters { r"C:\Users\me\site" } else { "/home/me/site" };
        Self {
            id: if pair.id.is_empty() { filemar_core::ids::new_id() } else { pair.id.clone() },
            name: field(&pair.name, t("cloud.pair_name_placeholder"), 1, window, cx),
            local: field(&pair.local, example_local, 1, window, cx),
            remote: field(&pair.remote, "user@host:/srv/site", 1, window, cx),
            excludes: field(&excludes, "*.tmp\nnode_modules/\n.git/", EXCLUDE_ROWS, window, cx),
            direction: pair.direction,
            delete: pair.delete,
            preview: Preview::None,
            runs: 0,
            editing,
        }
    }

    /// The pair as entered.
    fn pair(&self, cx: &App) -> SyncPair {
        let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_owned();
        SyncPair {
            id: self.id.clone(),
            name: text(&self.name),
            local: text(&self.local),
            remote: text(&self.remote),
            direction: self.direction,
            delete: self.delete,
            excludes: text(&self.excludes)
                .lines()
                .map(str::trim)
                .filter(|e| !e.is_empty())
                .map(str::to_owned)
                .collect(),
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let pair = self.pair(cx);
        if pair.problem().is_none() {
            cx.emit(SyncPairEvent::Save(pair));
        }
    }

    /// The dry run on a worker.
    fn preview(&mut self, cx: &mut Context<Self>) {
        let pair = self.pair(cx);
        let shared = Shared::get(cx);
        let platform = shared.platform;
        let repaint = shared.network.repaint();
        let Some(rsync) = crate::sync::rsync(platform, &shared.settings.cloud.rsync.program, &repaint) else { return };
        let Some(program) = rsync.program else {
            self.preview = Preview::Done(Err(t("cloud.rsync_missing").to_owned()));
            cx.notify();
            return;
        };
        self.runs += 1;
        let run = self.runs;
        self.preview = Preview::Running(run);
        let (tx, rx) = futures::channel::oneshot::channel();
        spawn_worker("rsync-preview", move || {
            let _ = tx.send(crate::sync::job::dry_run(platform, &program, &pair, rsync.style));
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                // Only the newest run's result: an older one counted with other options (`--delete` off).
                if matches!(this.preview, Preview::Running(r) if r == run) {
                    this.preview = Preview::Done(result);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = Some(t("ops.choose_folder").into());
        let chosen =
            cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt });
        let input = self.local.clone();
        cx.spawn_in(window, async move |_, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(folder) = paths.into_iter().next() else { return };
            input.update(cx, |input, cx| input.set_text(folder.to_string_lossy().into_owned(), cx));
        })
        .detach();
    }

    /// What the preview line says, and whether it is an error.
    fn preview_text(&self) -> Option<(String, bool)> {
        match &self.preview {
            Preview::None => None,
            Preview::Running(_) => Some((t("cloud.preview_running").to_owned(), false)),
            Preview::Done(Ok(run)) => Some((filemar_core::tf!("cloud.preview_counts", run.send, run.delete), false)),
            Preview::Done(Err(e)) => Some((e.clone(), true)),
        }
    }
}

impl Render for SyncPairDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let label = |text: &'static str| div().mt(px(10.0)).mb(px(4.0)).child(t(text));
        let pair = self.pair(cx);
        let problem = pair.problem();
        let save_text = if self.editing { t("common.save") } else { t("cloud.add_pair") };
        let save = match problem {
            None => {
                widgets::primary_button("pair_save", save_text, p).on_click(cx.listener(|this, _, _, cx| this.save(cx)))
            }
            Some(_) => controls::disabled_button("pair_save", save_text, p),
        };
        let cancel = widgets::button("pair_cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SyncPairEvent::Cancel)));
        let preview = match (problem, &self.preview) {
            (None, Preview::Running(_)) | (Some(_), _) => {
                controls::disabled_button("pair_preview", t("cloud.preview"), p)
            }
            (None, _) => widgets::button("pair_preview", t("cloud.preview"), p)
                .on_click(cx.listener(|this, _, _, cx| this.preview(cx))),
        };
        let browse = widgets::button("pair_browse", t("cloud.browse"), p)
            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx)));
        let directions = [(Direction::Upload, t("cloud.upload")), (Direction::Download, t("cloud.download"))];
        let direction = controls::radio_group("pair_direction", self.direction, &directions, p, {
            let weak = cx.weak_entity();
            move |d, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.direction = d;
                    this.preview = Preview::None;
                    cx.notify();
                });
            }
        });
        let delete = widgets::checkbox("pair_delete", self.delete, t("cloud.delete_on_target"), p).on_click(
            cx.listener(|this, _, _, cx| {
                this.delete = !this.delete;
                this.preview = Preview::None;
                cx.notify();
            }),
        );
        let small = |text: String, color| div().text_size(px(m::FONT_SMALL)).text_color(color).child(text);
        let mut status = match (problem, self.preview_text()) {
            (Some(id), _) => Some(small(t(id).to_owned(), p.text_secondary)),
            (None, Some((text, error))) => {
                Some(small(text, if error { controls::error_color(p) } else { p.text_secondary }))
            }
            (None, None) => None,
        };
        if self.delete && status.is_none() {
            status = Some(small(t("cloud.delete_warning").to_owned(), controls::warn_color(p)));
        }
        let title = if self.editing { t("cloud.edit_pair_title") } else { t("cloud.new_pair_title") };
        modal::dialog_frame(m::CONFIRM_WIDTH + 140.0, p)
            .id("sync_pair")
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    cx.emit(SyncPairEvent::Cancel);
                }
            }))
            .child(controls::heading(title, m::FONT_HEADING))
            .child(label(tr_mark!("cloud.pair_name")))
            .child(widgets::text_field(&self.name, p, window, cx))
            .child(label(tr_mark!("cloud.local_folder")))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(div().flex_1().child(widgets::text_field(&self.local, p, window, cx)))
                    .child(browse),
            )
            .child(label(tr_mark!("cloud.remote_folder")))
            .child(widgets::text_field(&self.remote, p, window, cx))
            .child(label(tr_mark!("cloud.direction")))
            .child(direction)
            .child(div().mt(px(8.0)).child(delete))
            .child(label(tr_mark!("cloud.excludes")))
            .child(widgets::text_area_field(&self.excludes, p, window, cx))
            .child(div().mt(px(10.0)).min_h(px(16.0)).children(status))
            .child(modal::button_row([preview.into_any_element(), save.into_any_element(), cancel.into_any_element()]))
    }
}
