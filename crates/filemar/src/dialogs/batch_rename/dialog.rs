//! The batch rename dialog's entity: its plan, its fields and the worker that renames.

use super::inputs::{CounterDigits, CounterStart, Inputs};
use super::plan::RenamePlan;
use crate::widgets::bounded::Bounded;
use crate::widgets::number_field::{NumberEvent, NumberField};
use crate::widgets::{InputEvent, TextInput};
use filemar_fs::path::PathKey;
use filemar_fs::rename::{self, RenameOptions, RenameResult, RenameSource};
use filemar_i18n::t;
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Window};
use std::collections::HashSet;
use std::path::PathBuf;

/// Follows a number field of the dialog: `apply` stores its value in the options.
fn follow<T: Bounded>(
    field: &Entity<NumberField<T>>,
    apply: fn(&mut RenameOptions, T),
    cx: &mut Context<BatchRename>,
) -> Subscription {
    cx.subscribe(field, move |this, _, e: &NumberEvent<T>, cx| match e {
        NumberEvent::Changed(v) => {
            let v = *v;
            this.plan.change(|o| apply(o, v));
            cx.notify();
        }
        NumberEvent::Submit => this.start(cx),
        NumberEvent::Cancel => cx.emit(RenameOutcome::Cancelled),
    })
}

pub(crate) enum RenameOutcome {
    Cancelled,
    /// Renames done (for the undo stack and the status bar), in `folder`; `options` are remembered for next time.
    Done {
        folder: PathBuf,
        result: RenameResult,
        options: RenameOptions,
    },
}

pub(crate) struct BatchRename {
    plan: RenamePlan,
    running: bool,
    inputs: Inputs,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<RenameOutcome> for BatchRename {}

/// The dialog opens with the Find field focused.
impl Focusable for BatchRename {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.inputs.search.read(cx).focus_handle(cx)
    }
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
    pub(crate) fn new(
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<PathKey>,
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
                    this.plan.change(|o| match field {
                        Field::Search => o.search = text,
                        Field::Replace => o.replace = text,
                        Field::Pattern => o.pattern = text,
                    });
                    cx.notify();
                }
                InputEvent::Submit => this.start(cx),
                InputEvent::Cancel => cx.emit(RenameOutcome::Cancelled),
                _ => {}
            }));
            input
        };
        let search = input(&options.search, t("rename.e_g_img"), Field::Search, cx);
        let replace = input(&options.replace, t("rename.e_g_holiday"), Field::Replace, cx);
        let pattern = input(&options.pattern, "{name}_{n}", Field::Pattern, cx);
        let start = CounterStart::snapped(i64::from(options.start));
        let start = cx.new(|cx| NumberField::new(start, window, cx));
        let digits = CounterDigits::snapped(i64::from(options.digits));
        let digits = cx.new(|cx| NumberField::new(digits, window, cx));
        subs.push(follow(&start, |o, v| o.start = v.0, cx));
        subs.push(follow(&digits, |o, v| o.digits = v.0, cx));
        BatchRename {
            plan: RenamePlan::new(folder, sources, existing, options),
            running: false,
            inputs: Inputs { search, replace, pattern, start, digits },
            focus: cx.focus_handle(),
            _subs: subs,
        }
    }

    pub(super) fn plan(&self) -> &RenamePlan {
        &self.plan
    }

    pub(super) fn inputs(&self) -> &Inputs {
        &self.inputs
    }

    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// The renames run (the dialog shows only that and cannot be cancelled).
    pub(crate) fn running(&self) -> bool {
        self.running
    }

    /// Changes an option from a check box or choice and updates the preview.
    pub(super) fn change(&mut self, f: impl FnOnce(&mut RenameOptions), cx: &mut Context<Self>) {
        self.plan.change(f);
        cx.notify();
    }

    /// Starts the renames on a worker ("Rename n items" or Enter); does nothing without changes.
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        if self.running || self.plan.changes() == 0 {
            return;
        }
        let pairs = self.plan.pairs();
        let folder = self.plan.folder().to_owned();
        let case = filemar_platform::current().path_case();
        filemar_ui_base::worker::run(
            cx,
            "batch-rename",
            move || rename::execute(&folder, &pairs, case),
            |this, result, cx| {
                let Some(result) = result else { return };
                let (folder, options) = (this.plan.folder().to_owned(), this.plan.options().clone());
                cx.emit(RenameOutcome::Done { folder, result, options });
            },
        );
        self.running = true;
        cx.notify();
    }
}
