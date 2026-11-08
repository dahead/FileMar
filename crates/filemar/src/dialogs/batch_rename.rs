//! Batch rename (F2 with several items selected): search and replace (literal or regex), a name pattern with
//! `{name}`, `{n}`, `{date}`, `{today}`, case conversion, and a live preview that marks conflicts. The preview is
//! computed on the UI thread from names in memory (no I/O); the renames run on a worker and come back as one
//! [`RenameOutcome::Done`] for the undo stack. The drawing is in `rename_view`.

use super::{cycle_focus, spawn_worker};
use crate::widgets::number_field::{NumberEvent, NumberField};
use crate::widgets::{InputEvent, TextInput};

use filemar_core::i18n::t;
use filemar_core::rename::{self, FolderContext, RenameOptions, RenamePreview, RenameResult, RenameSource};
use filemar_platform::Platform;
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Task, Window};
use std::collections::HashSet;
use std::path::PathBuf;

pub enum RenameOutcome {
    Cancelled,
    /// Renames done (for the undo stack and the status bar), in `folder`; `options` are remembered for next time.
    Done {
        folder: PathBuf,
        result: RenameResult,
        options: RenameOptions,
    },
}

pub struct BatchRename {
    platform: &'static dyn Platform,
    folder: PathBuf,
    pub(super) sources: Vec<RenameSource>,
    /// Name keys (case rules of the platform) of everything in the folder.
    existing: HashSet<String>,
    pub options: RenameOptions,
    computed: Option<RenameOptions>,
    pub(super) previews: Vec<RenamePreview>,
    pub(crate) running: bool,
    _task: Option<Task<()>>,
    pub(super) search: Entity<TextInput>,
    pub(super) replace: Entity<TextInput>,
    pub(super) pattern: Entity<TextInput>,
    pub(super) start: Entity<NumberField>,
    pub(super) digits: Entity<NumberField>,
    pub(super) focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<RenameOutcome> for BatchRename {}

/// The dialog opens with the Find field focused.
impl Focusable for BatchRename {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }
}

/// `{date}` / `{today}`: the date part of the date format chosen in the settings.
fn date(unix: i64) -> String {
    let mut out = String::new();
    filemar_core::datetime::current().write_date(unix, &mut out);
    out
}

/// Which text field an input belongs to.
#[derive(Clone, Copy)]
enum Field {
    Search,
    Replace,
    Pattern,
}

impl BatchRename {
    /// Renames `sources` in `folder`; `existing` holds the name keys of everything in the folder (conflicts),
    /// `options` the last used options.
    pub fn new(
        platform: &'static dyn Platform,
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<String>,
        options: RenameOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subs = Vec::new();
        let mut input = |text: &str, placeholder: &str, field: Field, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            let input = cx.new(|cx| TextInput::new(window, cx).with_placeholder(placeholder));
            input.update(cx, |i, cx| i.set_text(text, cx));
            subs.push(cx.subscribe(&input, move |this, input, e: &InputEvent, cx| match e {
                InputEvent::Changed => {
                    let text = input.read(cx).text().to_owned();
                    match field {
                        Field::Search => this.options.search = text,
                        Field::Replace => this.options.replace = text,
                        Field::Pattern => this.options.pattern = text,
                    }
                    this.recompute();
                    cx.notify();
                }
                InputEvent::Submit => this.start(cx),
                InputEvent::Cancel => cx.emit(RenameOutcome::Cancelled),
                _ => {}
            }));
            input
        };
        let search = input(&options.search, t("e.g. IMG_"), Field::Search, cx);
        let replace = input(&options.replace, t("e.g. Holiday "), Field::Replace, cx);
        let pattern = input(&options.pattern, "{name}_{n}", Field::Pattern, cx);
        let start = cx.new(|cx| NumberField::new(i64::from(options.start), 0, 1_000_000, window, cx));
        let digits = cx.new(|cx| NumberField::new(i64::from(options.digits), 1, 10, window, cx));
        for (field, is_start) in [(&start, true), (&digits, false)] {
            subs.push(cx.subscribe(field, move |this, _, e: &NumberEvent, cx| match e {
                NumberEvent::Changed(v) => {
                    if is_start {
                        this.options.start = *v as u32;
                    } else {
                        this.options.digits = *v as u8;
                    }
                    this.recompute();
                    cx.notify();
                }
                NumberEvent::Submit => this.start(cx),
                NumberEvent::Cancel => cx.emit(RenameOutcome::Cancelled),
            }));
        }
        let mut this = BatchRename {
            platform,
            folder,
            sources,
            existing,
            options,
            computed: None,
            previews: Vec::new(),
            running: false,
            _task: None,
            search,
            replace,
            pattern,
            start,
            digits,
            focus: cx.focus_handle(),
            _subs: subs,
        };
        this.recompute();
        this
    }

    /// Recomputes the preview when the options changed.
    pub(super) fn recompute(&mut self) {
        if self.computed.as_ref() == Some(&self.options) {
            return;
        }
        let case = self.platform.path_case();
        let exists = |name: &str| self.existing.contains(&case.key(name).into_owned());
        let ctx = FolderContext {
            rules: self.platform.name_rules(),
            case,
            exists: &exists,
            date: &date,
            today: date(filemar_core::datetime::now()),
        };
        self.previews = rename::preview(&self.sources, &self.options, &ctx);
        self.computed = Some(self.options.clone());
    }

    /// Changes an option from a check box or choice and updates the preview.
    pub(super) fn change(&mut self, f: impl FnOnce(&mut RenameOptions), cx: &mut Context<Self>) {
        f(&mut self.options);
        self.recompute();
        cx.notify();
    }

    pub(super) fn changes(&self) -> usize {
        self.previews.iter().filter(|r| r.is_change()).count()
    }

    /// The fields in Tab order.
    pub(super) fn focus_order(&self, cx: &App) -> Vec<FocusHandle> {
        vec![
            self.search.read(cx).focus_handle(cx),
            self.replace.read(cx).focus_handle(cx),
            self.pattern.read(cx).focus_handle(cx),
            self.start.read(cx).focus_handle(cx),
            self.digits.read(cx).focus_handle(cx),
        ]
    }

    pub(super) fn tab(&self, back: bool, window: &mut Window, cx: &mut App) {
        cycle_focus(&self.focus_order(cx), back, window, cx);
    }

    /// The preview for the current options (self-test).
    pub fn bench_previews(&mut self) -> &[RenamePreview] {
        self.recompute();
        &self.previews
    }

    /// "Rename n items" (self-test).
    pub fn bench_start(&mut self, cx: &mut Context<Self>) {
        self.start(cx);
    }

    /// Starts the renames on a worker ("Rename n items" or Enter); does nothing without changes.
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        self.recompute();
        if self.running || self.changes() == 0 {
            return;
        }
        let pairs: Vec<(String, String)> =
            self.previews.iter().filter(|r| r.is_change()).map(|r| (r.old.clone(), r.new.clone())).collect();
        let (tx, rx) = futures::channel::oneshot::channel();
        let folder = self.folder.clone();
        let case = self.platform.path_case();
        spawn_worker("batch-rename", move || {
            let _ = tx.send(rename::execute(&folder, &pairs, case));
        });
        self.running = true;
        self._task = Some(cx.spawn(async move |this, cx| {
            let Ok(result) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                let (folder, options) = (this.folder.clone(), this.options.clone());
                cx.emit(RenameOutcome::Done { folder, result, options });
            });
        }));
        cx.notify();
    }
}
