//! The batch rename dialog's entity: its plan, its fields (a row of them per replacement rule), its size, the row
//! selected in the preview and the worker that renames.

use super::columns::{ColumnDrag, SizedColumn};
use super::hand_name::NameEdit;
use super::inputs::{CounterStart, Inputs, RuleFields, RuleId};
use super::layout::{DialogLayout, LayoutDrag};
use super::plan::RenamePlan;
use super::presets::Presets;
use crate::widgets::bounded::Bounded;
use crate::widgets::modal;
use crate::widgets::number_field::{NumberEvent, NumberField};
use crate::widgets::{InputEvent, TextInput};
use filemar_fs::path::PathKey;
use filemar_fs::rename::{self, RenameRecipe, RenameResult, RenameSource, Replacement};
use filemar_i18n::t;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollStrategy, Subscription,
    UniformListScrollHandle, Window,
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

/// Which text of the recipe a text field holds.
#[derive(Clone, Copy)]
enum Field {
    Search(RuleId),
    Replace(RuleId),
    Pattern,
}

/// A text field for `field` holding `text`, and the subscription that keeps the recipe up to date.
fn text_field(
    text: &str,
    placeholder: &str,
    field: Field,
    window: &mut Window,
    cx: &mut Context<BatchRename>,
) -> (Entity<TextInput>, Subscription) {
    let placeholder = placeholder.to_owned();
    let input = cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(placeholder));
    input.update(cx, |i, cx| i.set_text(text, cx));
    let sub = cx.subscribe(&input, move |this, input, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            let text = input.read(cx).text().to_owned();
            match field {
                Field::Search(id) => this.change_rule(id, |r| r.search = text, cx),
                Field::Replace(id) => this.change_rule(id, |r| r.replace = text, cx),
                Field::Pattern => this.change(|r| r.pattern = text, cx),
            }
        }
        InputEvent::Submit => this.start(cx),
        InputEvent::Cancel => this.cancel(cx),
        _ => {}
    });
    (input, sub)
}

/// How the dialog ends; the window keeps its size for next time either way.
pub(crate) enum RenameOutcome {
    Cancelled {
        layout: DialogLayout,
    },
    /// "Open folder" in the preset menu: the list shows the preset `folder` (made when missing).
    ShowPresets {
        folder: PathBuf,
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
    /// The id the next rule row gets.
    next_rule: u64,
    layout: DialogLayout,
    /// A drag at the grip or at a column border that runs.
    drag: Option<LayoutDrag>,
    preview_scroll: UniformListScrollHandle,
    /// The row selected in the preview (the keys of the preview act on it).
    selected: Option<usize>,
    /// The preview's keyboard focus.
    table_focus: FocusHandle,
    /// A new name being typed in a row of the preview.
    name_edit: Option<NameEdit>,
    presets: Presets,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<RenameOutcome> for BatchRename {}

/// The dialog opens with the first rule's Find field focused.
impl Focusable for BatchRename {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.inputs.rules.first() {
            Some(rule) => rule.search.read(cx).focus_handle(cx),
            None => self.inputs.pattern.read(cx).focus_handle(cx),
        }
    }
}

impl BatchRename {
    /// Renames `sources` in `folder`; `existing` holds the name keys of everything in the folder (conflicts),
    /// `recipe` the last used recipe, `layout` the size it had last time.
    pub(crate) fn new(
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<PathKey>,
        mut recipe: RenameRecipe,
        layout: DialogLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if recipe.replacements.is_empty() {
            recipe.replacements.push(Replacement::default());
        }
        let mut next_rule = 0;
        let rules = recipe.replacements.iter().map(|r| rule_fields(r, &mut next_rule, window, cx)).collect();
        let (pattern, pattern_sub) = text_field(&recipe.pattern, "{name}_{n}", Field::Pattern, window, cx);
        let start = CounterStart::snapped(i64::from(recipe.counter.start));
        let start = cx.new(|cx| NumberField::new(start, modal::layer(), window, cx));
        let digits = cx.new(|cx| NumberField::new(recipe.counter.digits, modal::layer(), window, cx));
        let subs = vec![
            pattern_sub,
            follow(&start, |r, v| r.counter.start = v.0, cx),
            follow(&digits, |r, v| r.counter.digits = v, cx),
        ];
        let mut dialog = BatchRename {
            plan: RenamePlan::new(folder, sources, existing, recipe),
            running: false,
            inputs: Inputs { rules, pattern, start, digits },
            next_rule,
            layout,
            drag: None,
            preview_scroll: UniformListScrollHandle::new(),
            selected: None,
            table_focus: cx.focus_handle(),
            name_edit: None,
            presets: Presets::new(),
            focus: cx.focus_handle(),
            _subs: subs,
        };
        dialog.reload_presets(None, cx);
        dialog
    }

    /// Takes `recipe` (a preset): new fields for its rules, its pattern and counter in theirs.
    pub(super) fn set_recipe(&mut self, mut recipe: RenameRecipe, window: &mut Window, cx: &mut Context<Self>) {
        if recipe.replacements.is_empty() {
            recipe.replacements.push(Replacement::default());
        }
        self.inputs.rules =
            recipe.replacements.iter().map(|r| rule_fields(r, &mut self.next_rule, window, cx)).collect();
        self.inputs.pattern.update(cx, |i, cx| i.set_text(recipe.pattern.clone(), cx));
        let start = CounterStart::snapped(i64::from(recipe.counter.start));
        self.inputs.start.update(cx, |f, cx| f.set_value(start, cx));
        let digits = recipe.counter.digits;
        self.inputs.digits.update(cx, |f, cx| f.set_value(digits, cx));
        self.change(|r| *r = recipe, cx);
    }

    pub(super) fn presets(&self) -> &Presets {
        &self.presets
    }

    pub(super) fn presets_mut(&mut self) -> &mut Presets {
        &mut self.presets
    }

    /// Changes the rule `id` and updates the preview.
    pub(super) fn change_rule(&mut self, id: RuleId, f: impl FnOnce(&mut Replacement), cx: &mut Context<Self>) {
        let Some(index) = self.inputs.rule_index(id) else { return };
        self.change(|r| f(&mut r.replacements[index]), cx);
    }

    /// Adds an empty rule at the end and puts the keyboard focus in its Find field.
    pub(super) fn add_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rule = Replacement::default();
        let fields = rule_fields(&rule, &mut self.next_rule, window, cx);
        TextInput::focus(&fields.search, window, cx);
        self.inputs.rules.push(fields);
        self.change(|r| r.replacements.push(rule), cx);
    }

    /// Removes the rule `id`; the last one left is emptied instead.
    pub(super) fn remove_rule(&mut self, id: RuleId, cx: &mut Context<Self>) {
        let Some(index) = self.inputs.rule_index(id) else { return };
        if self.inputs.rules.len() == 1 {
            let fields = &self.inputs.rules[0];
            fields.search.update(cx, |i, cx| i.set_text("", cx));
            fields.replace.update(cx, |i, cx| i.set_text("", cx));
            self.change(|r| r.replacements[0] = Replacement::default(), cx);
            return;
        }
        self.inputs.rules.remove(index);
        self.change(|r| _ = r.replacements.remove(index), cx);
    }

    /// Moves the rule `id` to place `to` (rules apply in this order).
    pub(super) fn move_rule(&mut self, id: RuleId, to: usize, cx: &mut Context<Self>) {
        let Some(from) = self.inputs.rule_index(id) else { return };
        let to = to.min(self.inputs.rules.len() - 1);
        if from == to {
            return;
        }
        let fields = self.inputs.rules.remove(from);
        self.inputs.rules.insert(to, fields);
        self.change(
            |r| {
                let rule = r.replacements.remove(from);
                r.replacements.insert(to, rule);
            },
            cx,
        );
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

    /// A drag at the grip starts at `from`.
    pub(super) fn start_resize(
        &mut self,
        from: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = filemar_ui_base::theme::palette(
            crate::app_state::settings_store::SettingsStore::read(cx).appearance.theme,
            window,
            cx,
        );
        self.drag = Some(LayoutDrag::Grip(self.layout.size().start_resize(from, window.viewport_size(), p)));
    }

    /// A drag at the right border of `column` starts at `from`.
    pub(super) fn start_column_drag(&mut self, column: SizedColumn, from: gpui::Point<gpui::Pixels>) {
        self.drag = Some(LayoutDrag::Column(ColumnDrag::new(column, from, self.layout.columns())));
    }

    /// A double click on the right border of `column`.
    pub(super) fn reset_column(&mut self, column: SizedColumn, cx: &mut Context<Self>) {
        self.layout.reset_column(column);
        cx.notify();
    }

    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The pointer of a drag moved to `at`.
    pub(super) fn drag_to(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag {
            self.layout.drag_to(drag, at);
            cx.notify();
        }
    }

    pub(super) fn end_drag(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        cx.notify();
    }

    pub(super) fn table_focus(&self) -> &FocusHandle {
        &self.table_focus
    }

    pub(super) fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub(super) fn set_selected(&mut self, index: usize) {
        self.selected = Some(index);
    }

    pub(super) fn name_edit(&self) -> Option<&NameEdit> {
        self.name_edit.as_ref()
    }

    pub(super) fn name_edit_mut(&mut self) -> &mut Option<NameEdit> {
        &mut self.name_edit
    }

    /// Selects the row `index` and gives the preview the keyboard focus.
    pub(super) fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(index);
        window.focus(&self.table_focus, cx);
        cx.notify();
    }

    /// Moves the selection by `step` and scrolls it into view.
    pub(super) fn step_selection(&mut self, step: RowStep, cx: &mut Context<Self>) {
        let Some(index) = step.from(self.selected, self.plan.count()) else { return };
        self.selected = Some(index);
        self.preview_scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Includes the item at `index` or leaves it out.
    pub(super) fn toggle_item(&mut self, index: usize, cx: &mut Context<Self>) {
        self.plan.toggle(index);
        cx.notify();
    }

    /// The check box above the column: includes every item, or leaves all out when all are included.
    pub(super) fn toggle_all(&mut self, cx: &mut Context<Self>) {
        self.plan.toggle_all();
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

/// A move of the preview's selection by a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowStep {
    Previous,
    Next,
    First,
    Last,
}

impl RowStep {
    /// The row selected after the step from `current` among `count` rows (the first or last when none is).
    fn from(self, current: Option<usize>, count: usize) -> Option<usize> {
        let last = count.checked_sub(1)?;
        Some(match (self, current) {
            (RowStep::First, _) | (RowStep::Next, None) => 0,
            (RowStep::Last, _) | (RowStep::Previous, None) => last,
            (RowStep::Previous, Some(i)) => i.saturating_sub(1),
            (RowStep::Next, Some(i)) => (i + 1).min(last),
        })
    }
}

/// The text fields of `rule` with a new id.
fn rule_fields(rule: &Replacement, next: &mut u64, window: &mut Window, cx: &mut Context<BatchRename>) -> RuleFields {
    let id = RuleId(*next);
    *next += 1;
    let (search, search_sub) = text_field(&rule.search, t("rename.e_g_img"), Field::Search(id), window, cx);
    let (replace, replace_sub) = text_field(&rule.replace, t("rename.e_g_holiday"), Field::Replace(id), window, cx);
    RuleFields { id, search, replace, _subs: [search_sub, replace_sub] }
}
