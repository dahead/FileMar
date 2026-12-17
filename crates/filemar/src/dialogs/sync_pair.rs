//! The "Sync pair" dialog (new or edited rsync pair): name, local folder (with the system's folder picker), remote
//! (`user@host:/path` over ssh, or another local folder), direction, `--delete` with a warning of what it deletes
//! on the target, exclude patterns (one per line), and "Preview": a dry run on a worker that counts the files to send and to
//! delete. Save stores the pair; the dialog checks the input while typing and names what is missing.

use crate::app_state::settings_store::SettingsStore;
use crate::dialogs::DialogMode;
use crate::network::NetworkMonitor;
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::cloud::{Direction, DryRun, SyncFailure, SyncPair, SyncPairId};
use filemar_core::copy_path::PathStyle;
use filemar_core::keys::Key;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::notice::{Notice, Severity, Shown};
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use std::path::Path;

/// Lines of the exclude field shown without scrolling.
const EXCLUDE_ROWS: usize = 4;

pub(crate) enum SyncPairEvent {
    Cancel,
    Save(SyncPair),
}

/// Names one dry run of the dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RunId(u64);

impl RunId {
    fn next(self) -> RunId {
        RunId(self.0 + 1)
    }
}

/// The preview's state.
enum Preview {
    None,
    /// This dry run runs (a newer one replaces it: its result is not shown).
    Running(RunId),
    /// No rsync program was found.
    NoProgram,
    Done(Result<DryRun, SyncFailure>),
}

pub(crate) struct SyncPairDialog {
    /// The pair's id (kept when editing, new for a new pair).
    id: SyncPairId,
    name: Entity<TextInput>,
    local: Entity<TextInput>,
    remote: Entity<TextInput>,
    excludes: Entity<TextInput>,
    direction: Direction,
    delete: bool,
    preview: Preview,
    /// The last dry run started.
    last_run: RunId,
    mode: DialogMode,
}

impl EventEmitter<SyncPairEvent> for SyncPairDialog {}

impl Focusable for SyncPairDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let field = if self.local.read(cx).text().is_empty() { &self.local } else { &self.remote };
        field.read(cx).focus_handle(cx)
    }
}

impl SyncPairDialog {
    /// Filled with `pair`; `mode` says whether it is stored already (the title and Save's text follow).
    pub(crate) fn new(pair: SyncPair, mode: DialogMode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // `rows` above 1: a multi-line field, where Enter starts a line and Ctrl+Enter saves.
        let field = |text: &str, placeholder: &str, rows: usize, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            let input = cx.new(|cx| {
                let input = TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(placeholder);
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
        let local_text = pair.local.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let remote_text = pair.remote.as_ref().map(ToString::to_string).unwrap_or_default();
        let example_local = match filemar_platform::current().capabilities().os.path_style() {
            PathStyle::Windows => r"C:\Users\me\site",
            PathStyle::Unix => "/home/me/site",
        };
        Self {
            id: pair.id,
            name: field(&pair.name, t("cloud.pair_name_placeholder"), 1, window, cx),
            local: field(&local_text, example_local, 1, window, cx),
            remote: field(&remote_text, "user@host:/srv/site", 1, window, cx),
            excludes: field(&excludes, "*.tmp\nnode_modules/\n.git/", EXCLUDE_ROWS, window, cx),
            direction: pair.direction,
            delete: pair.delete,
            preview: Preview::None,
            last_run: RunId::default(),
            mode,
        }
    }

    /// The pair as entered.
    fn pair(&self, cx: &App) -> SyncPair {
        let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_owned();
        SyncPair {
            id: self.id,
            name: text(&self.name),
            local: Some(text(&self.local))
                .filter(|t| !t.is_empty())
                .and_then(|t| crate::archive::local_path(Path::new(&t))),
            remote: text(&self.remote).parse().ok(),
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
        let settings = SettingsStore::read(cx);
        let repaint = NetworkMonitor::get(cx).repaint();
        let Some(rsync) = crate::sync::rsync(&settings.tools.cloud.rsync.program, &repaint, cx) else { return };
        let Some(program) = rsync.program else {
            self.preview = Preview::NoProgram;
            cx.notify();
            return;
        };
        self.last_run = self.last_run.next();
        let run = self.last_run;
        self.preview = Preview::Running(run);
        let work = move || crate::sync::job::dry_run(&program, &pair, rsync.flavor);
        filemar_ui_base::worker::run(cx, "rsync-preview", work, move |this, result, cx| {
            let Some(result) = result else { return };
            // Only the newest run's result: an older one counted with other options (`--delete` off).
            if matches!(this.preview, Preview::Running(r) if r == run) {
                this.preview = Preview::Done(result);
            }
            cx.notify();
        });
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

    /// What the preview line says.
    fn preview_text(&self) -> Option<Shown> {
        let notice = match &self.preview {
            Preview::None => return None,
            Preview::Running(_) => Notice::info(t("cloud.preview_running")),
            Preview::Done(Ok(run)) => Notice::info(filemar_i18n::tf!("cloud.preview_counts", run.send, run.delete)),
            Preview::NoProgram => Notice::error(t("cloud.rsync_missing")),
            Preview::Done(Err(e)) => Notice::error(e.to_string()),
        };
        Some(notice.shown())
    }
}

impl Render for SyncPairDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let label = |text: &'static str| div().mt(px(10.0)).mb(px(4.0)).child(t(text));
        let pair = self.pair(cx);
        let problem = pair.problem();
        let save_text = match self.mode {
            DialogMode::Edit => t("common.save"),
            DialogMode::New => t("cloud.add_pair"),
        };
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
        let direction = controls::radio_group("pair_direction", self.direction, p, {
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
            (Some(problem), _) => Some(small(problem.to_string(), p.text_secondary)),
            (None, Some(shown)) => {
                let color = match shown.severity {
                    Severity::Error => Tone::Error.color(p),
                    Severity::Info => p.text_secondary,
                };
                Some(small(shown.text.to_string(), color))
            }
            (None, None) => None,
        };
        if self.delete && status.is_none() {
            status = Some(small(t("cloud.delete_warning").to_owned(), Tone::Warning.color(p)));
        }
        let title = match self.mode {
            DialogMode::Edit => t("cloud.edit_pair_title"),
            DialogMode::New => t("cloud.new_pair_title"),
        };
        modal::dialog_frame(m::CONFIRM_WIDTH + 140.0, p)
            .id("sync_pair")
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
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
