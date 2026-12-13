//! The batch rename dialog's entity: its plan, its fields, its size and the worker that renames.

use super::inputs::{CounterStart, Inputs};
use super::layout::{DialogLayout, Resize};
use super::plan::RenamePlan;
use crate::widgets::bounded::Bounded;
use crate::widgets::number_field::{NumberEvent, NumberField};
use crate::widgets::{InputEvent, TextInput};
use filemar_fs::path::PathKey;
use filemar_fs::rename::{self, RenameRecipe, RenameResult, RenameSource, Replacement};
use filemar_i18n::t;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, UniformListScrollHandle,
    Window,
};
use std::collections::HashSet;
use std::path::PathBuf;

/// Follows a number field of the dialog: `apply` stores its value in the recipe.
fn follow<T: Bounded>(
    field: &Entity<NumberField<T>>,
    apply: fn(&mut RenameRecipe, T),
    cx: &mut Context<BatchRename>,
) -> Subscription {
    cx.subscribe(field, move |this, _, e: &NumberEvent<T>, cx| match e {
        NumberEvent::Changed(v) => {
            let v = *v;
            this.plan.change(|o| apply(o, v));
            cx.notify();
        }
        NumberEvent::Submit => this.start(cx),
        NumberEvent::Cancel => this.cancel(cx),
    })
}

/// The recipe's first rule (made when there is none).
pub(super) fn first_rule(recipe: &mut RenameRecipe) -> &mut Replacement {
    if recipe.replacements.is_empty() {
        recipe.replacements.push(Replacement::default());
    }
    &mut recipe.replacements[0]
}

/// How the dialog ends; the window keeps its size for next time either way.
pub(crate) enum RenameOutcome {
    Cancelled {
        layout: DialogLayout,
    },
    /// Renames done (for the undo stack and the status bar), in `folder`; `recipe` is remembered for next time.
    Done {
        folder: PathBuf,
        result: RenameResult,
        recipe: RenameRecipe,
        layout: DialogLayout,
    },
}

pub(crate) struct BatchRename {
    plan: RenamePlan,
    running: bool,
    inputs: Inputs,
    layout: DialogLayout,
    /// A drag at the grip that runs.
    resize: Option<Resize>,
    preview_scroll: UniformListScrollHandle,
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
    /// `recipe` the last used recipe, `layout` the size it had last time.
    pub(crate) fn new(
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<PathKey>,
        recipe: RenameRecipe,
        layout: DialogLayout,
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
                    this.plan.change(|r| match field {
                        Field::Search => first_rule(r).search = text,
                        Field::Replace => first_rule(r).replace = text,
                        Field::Pattern => r.pattern = text,
                    });
                    cx.notify();
                }
                InputEvent::Submit => this.start(cx),
                InputEvent::Cancel => this.cancel(cx),
                _ => {}
            }));
            input
        };
        let rule = recipe.replacements.first().cloned().unwrap_or_default();
        let search = input(&rule.search, t("rename.e_g_img"), Field::Search, cx);
        let replace = input(&rule.replace, t("rename.e_g_holiday"), Field::Replace, cx);
        let pattern = input(&recipe.pattern, "{name}_{n}", Field::Pattern, cx);
        let start = CounterStart::snapped(i64::from(recipe.counter.start));
        let start = cx.new(|cx| NumberField::new(start, window, cx));
        let digits = cx.new(|cx| NumberField::new(recipe.counter.digits, window, cx));
        subs.push(follow(&start, |r, v| r.counter.start = v.0, cx));
        subs.push(follow(&digits, |r, v| r.counter.digits = v, cx));
        BatchRename {
            plan: RenamePlan::new(folder, sources, existing, recipe),
            running: false,
            inputs: Inputs { search, replace, pattern, start, digits },
            layout,
            resize: None,
            preview_scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            _subs: subs,
        }
    }

    pub(super) fn plan(&self) -> &RenamePlan {
        &self.plan
    }

    pub(super) fn plan_mut(&mut self) -> &mut RenamePlan {
        &mut self.plan
    }

    pub(super) fn preview_scroll(&self) -> &UniformListScrollHandle {
        &self.preview_scroll
    }

    pub(super) fn inputs(&self) -> &Inputs {
        &self.inputs
    }

    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    pub(super) fn layout(&self) -> DialogLayout {
        self.layout
    }

    pub(super) fn toggle_maximized(&mut self, cx: &mut Context<Self>) {
        self.layout.toggle_maximized();
        cx.notify();
    }

    /// A drag at the grip starts at `from` with the dialog `shown` this large.
    pub(super) fn start_resize(&mut self, from: gpui::Point<gpui::Pixels>, shown: gpui::Size<f32>) {
        self.resize = Some(Resize::new(from, shown));
    }

    pub(super) fn resizing(&self) -> bool {
        self.resize.is_some()
    }

    /// The pointer of a drag at the grip moved to `at`.
    pub(super) fn resize_to(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        if let Some(resize) = self.resize {
            self.layout.resize(resize.size_at(at));
            cx.notify();
        }
    }

    pub(super) fn end_resize(&mut self, cx: &mut Context<Self>) {
        self.resize = None;
        cx.notify();
    }

    /// Closes the dialog without renaming (Esc, Cancel, the X); not while the renames run.
    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) {
        if !self.running {
            cx.emit(RenameOutcome::Cancelled { layout: self.layout });
        }
    }

    /// What closing the dialog from outside (the X, a click beside it) answers; nothing while the renames run.
    pub(crate) fn cancelled(&self) -> Option<RenameOutcome> {
        (!self.running).then_some(RenameOutcome::Cancelled { layout: self.layout })
    }

    /// The renames run (the dialog shows only that and cannot be cancelled).
    pub(crate) fn running(&self) -> bool {
        self.running
    }

    /// Changes the recipe from a check box or choice and updates the preview.
    pub(super) fn change(&mut self, f: impl FnOnce(&mut RenameRecipe), cx: &mut Context<Self>) {
        self.plan.change(f);
        cx.notify();
    }

    /// Starts the renames on a worker ("Rename n items" or Enter); does nothing without changes.
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        if self.running || self.plan.changes() == 0 {
            return;
        }
        let renames = self.plan.renames();
        let folder = self.plan.folder().to_owned();
        let case = filemar_platform::current().path_case();
        filemar_ui_base::worker::run(
            cx,
            "batch-rename",
            move || rename::execute(&folder, &renames, case),
            |this, result, cx| {
                let Some(result) = result else { return };
                let (folder, recipe) = (this.plan.folder().to_owned(), this.plan.recipe().clone());
                cx.emit(RenameOutcome::Done { folder, result, recipe, layout: this.layout });
            },
        );
        self.running = true;
        cx.notify();
    }
}
