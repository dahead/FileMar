//! A widget surface (API 0.9, `abi::FmWidgetContent`): the controls of a plugin's dialog docked – text, password,
//! several lines, number, check box, drop-down, file or folder with Browse, notes, headings, an expander – plus a
//! text editor that takes the room left and buttons. Live in both directions: the state every window shares
//! (`plugins::surfaces::widgets`) is taken at each render when it changed, the user's changes go into it and to the
//! plugin (typing after a pause, a check box or a drop-down at once). A button sends every value; it is off while
//! a control is wrong, with the reason as its tooltip.

use super::SurfaceView;
use crate::dialogs::plugin_form_check::{field_error, reason};
use crate::plugins::surfaces::{Key, widgets as store};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::dropdown::{DropdownSlot, choice_entries, dropdown};
use crate::widgets::text_area::{AreaEvent, TextArea};
use crate::widgets::{self, InputEvent, TextInput, Tooltip, controls};
use filemar_core::i18n::t;
use filemar_core::secret::Secret;
use filemar_plugin_api::abi::{
    CONTROL_ADVANCED, CONTROL_BUTTON, CONTROL_CHECK, CONTROL_CHOICE, CONTROL_EDITOR, CONTROL_FILE, CONTROL_FOLDER,
    CONTROL_HEADING, CONTROL_MULTILINE, CONTROL_NOTE, CONTROL_PASSWORD,
};
use filemar_plugin_host::client::{Event, FormField};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::time::Duration;

/// Width of a drop-down.
const CHOICE_WIDTH: f32 = 220.0;

enum Control {
    Line(Entity<TextInput>),
    Area(Entity<TextArea>),
    Check(bool),
    /// The index of the chosen entry.
    Choice(usize),
    /// Buttons, notes, headings and the expander.
    Plain,
}

struct Field {
    def: FormField,
    control: Control,
    enabled: bool,
    /// The plugin's error (empty: none).
    error: String,
    /// A password shown in clear text.
    revealed: bool,
    /// Counts its changes; a typed change goes out when no newer one came during the pause.
    edits: u64,
}

pub(super) struct WidgetPane {
    key: Key,
    fields: Vec<Field>,
    /// The version of the shared state taken last.
    seen: u64,
    advanced_open: bool,
    menus: DropdownSlot,
}

impl WidgetPane {
    pub(super) fn new(key: Key, defs: &[FormField], window: &mut Window, cx: &mut Context<SurfaceView>) -> WidgetPane {
        let fields = defs
            .iter()
            .enumerate()
            .map(|(i, def)| {
                let state = store::get(&key, &def.id);
                let value = state.as_ref().map_or_else(|| def.value.clone(), |s| s.value.clone());
                let control = match def.kind {
                    CONTROL_NOTE | CONTROL_HEADING | CONTROL_ADVANCED | CONTROL_BUTTON => Control::Plain,
                    CONTROL_CHECK => Control::Check(&*value == "true"),
                    CONTROL_CHOICE => Control::Choice(def.choices.iter().position(|(v, _)| **v == *value).unwrap_or(0)),
                    CONTROL_MULTILINE | CONTROL_EDITOR => Control::Area(area(i, &value, cx)),
                    _ => Control::Line(line(i, def, &value, window, cx)),
                };
                let enabled = state.as_ref().map_or(def.enabled, |s| s.enabled);
                let error = state.map(|s| s.error).unwrap_or_default();
                let def = FormField { value: Secret::default(), ..def.clone() };
                Field { def, control, enabled, error, revealed: false, edits: 0 }
            })
            .collect();
        WidgetPane { key, fields, seen: store::version(), advanced_open: false, menus: DropdownSlot::default() }
    }

    /// The first field that takes text.
    pub(super) fn first_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.fields.iter().find_map(|f| match &f.control {
            Control::Line(input) if f.enabled => Some(input.read(cx).focus_handle(cx)),
            Control::Area(area) if f.enabled => Some(area.read(cx).focus_handle(cx)),
            _ => None,
        })
    }

    /// The value of field `i`; `None` for buttons, notes, headings and the expander.
    fn value(&self, i: usize, cx: &App) -> Option<Secret> {
        let f = &self.fields[i];
        Some(match &f.control {
            Control::Line(input) => input.read(cx).text().into(),
            Control::Area(area) => area.read(cx).text().into(),
            Control::Check(on) => if *on { "true" } else { "false" }.into(),
            Control::Choice(c) => f.def.choices.get(*c).map(|(v, _)| v.as_str()).unwrap_or_default().into(),
            Control::Plain => return None,
        })
    }

    /// Why the buttons are off: the first wrong field; `None`: they are on.
    fn problem(&self, cx: &App) -> Option<String> {
        (0..self.fields.len()).find_map(|i| {
            let f = &self.fields[i];
            let value = self.value(i, cx)?;
            let def = FormField { enabled: f.enabled, ..f.def.clone() };
            let plugin = (f.enabled && !f.error.is_empty()).then(|| f.error.clone());
            field_error(&def, &value).or(plugin).map(|e| reason(&f.def.label, &e))
        })
    }

    /// Takes what changed in the shared state since the last render (the plugin's values, states and errors, and
    /// the user's changes in other windows).
    fn sync(&mut self, cx: &mut App) {
        let version = store::version();
        if version == self.seen {
            return;
        }
        for (id, state) in store::changed_since(&self.key, self.seen) {
            let Some(at) = self.fields.iter().position(|f| f.def.id == id) else { continue };
            if self.value(at, cx).as_deref() != Some(&*state.value) {
                let f = &mut self.fields[at];
                match &mut f.control {
                    Control::Line(input) => {
                        input.update(cx, |input, cx| input.set_text(state.value.as_str().to_owned(), cx))
                    }
                    Control::Area(area) => {
                        area.update(cx, |area, cx| area.set_text(state.value.as_str().to_owned(), cx))
                    }
                    Control::Check(on) => *on = &*state.value == "true",
                    Control::Choice(c) => {
                        *c = f.def.choices.iter().position(|(v, _)| **v == *state.value).unwrap_or(*c);
                    }
                    Control::Plain => {}
                }
            }
            let f = &mut self.fields[at];
            if let Control::Area(area) = &f.control
                && f.enabled != state.enabled
            {
                let read_only = !state.enabled;
                area.update(cx, |area, cx| area.set_read_only(read_only, cx));
            }
            (f.enabled, f.error) = (state.enabled, state.error);
        }
        self.seen = version;
    }

    /// The indices of the fields shown now: those after the expander only while it is open.
    fn visible(&self) -> Vec<usize> {
        let mut past = false;
        (0..self.fields.len())
            .filter(|&i| {
                let shown = !past || self.advanced_open;
                past |= self.fields[i].def.kind == CONTROL_ADVANCED;
                shown
            })
            .collect()
    }
}

impl WidgetPane {
    pub(super) fn bench_index(&self, id: &str) -> Option<usize> {
        self.fields.iter().position(|f| f.def.id == id)
    }

    /// Puts `value` into the control `id`; its index.
    pub(super) fn bench_set(&mut self, id: &str, value: &str, cx: &mut App) -> Option<usize> {
        let at = self.bench_index(id)?;
        let f = &mut self.fields[at];
        match &mut f.control {
            Control::Line(input) => input.update(cx, |input, cx| input.set_text(value.to_owned(), cx)),
            Control::Area(area) => area.update(cx, |area, cx| area.set_text(value.to_owned(), cx)),
            Control::Check(on) => *on = value == "true",
            Control::Choice(c) => *c = f.def.choices.iter().position(|(v, _)| v == value)?,
            Control::Plain => return None,
        }
        Some(at)
    }

    pub(super) fn bench_value(&mut self, id: &str, cx: &mut App) -> Option<(String, bool)> {
        self.sync(cx);
        let at = self.bench_index(id)?;
        let value = self.value(at, cx).map(|v| v.as_str().to_owned()).unwrap_or_default();
        Some((value, self.fields[at].enabled))
    }

    pub(super) fn bench_problem(&mut self, cx: &mut App) -> Option<String> {
        self.sync(cx);
        self.problem(cx)
    }
}

impl SurfaceView {
    pub(super) fn widgets(&mut self) -> &mut WidgetPane {
        match &mut self.body {
            super::Body::Widgets(pane) => pane,
            super::Body::Nodes(_) => unreachable!("only a widget surface has controls"),
        }
    }

    /// Field `i` changed: the shared state takes its value, and the plugin hears it – a check box or drop-down at
    /// once, typing after a pause.
    pub(super) fn field_changed(&mut self, i: usize, cx: &mut Context<Self>) {
        let pane = self.widgets();
        let Some(value) = pane.value(i, cx) else { return };
        let f = &mut pane.fields[i];
        f.edits += 1;
        let (edits, typed, id) = (f.edits, matches!(f.control, Control::Line(_) | Control::Area(_)), f.def.id.clone());
        store::set_value(&pane.key, &id, value);
        if !typed {
            self.send_change(i, cx);
        } else {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(m::PLUGIN_FORM_LIVE_PAUSE_MS)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.widgets().fields.get(i).is_some_and(|f| f.edits == edits) {
                        this.send_change(i, cx);
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn send_change(&mut self, i: usize, cx: &mut Context<Self>) {
        let pane = self.widgets();
        let Some(value) = pane.value(i, cx) else { return };
        let control = pane.fields[i].def.id.clone();
        let event =
            Event::SurfaceChanged { surface: self.def.key.id.clone(), window: self.window.clone(), control, value };
        self.tell(event, cx);
    }

    /// Button `i` was pressed: the plugin gets every value, unless a control is wrong.
    pub(super) fn press(&mut self, i: usize, cx: &mut Context<Self>) {
        let pane = self.widgets();
        if pane.problem(cx).is_some() || !pane.fields[i].enabled {
            return;
        }
        let values = (0..pane.fields.len())
            .filter_map(|at| Some((pane.fields[at].def.id.clone(), pane.value(at, cx)?)))
            .collect();
        let button = pane.fields[i].def.id.clone();
        let event =
            Event::SurfaceButton { surface: self.def.key.id.clone(), window: self.window.clone(), button, values };
        self.tell(event, cx);
    }

    fn browse(&mut self, i: usize, folder: bool, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: !folder, directories: folder, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if let Some(Control::Line(input)) = this.widgets().fields.get(i).map(|f| &f.control) {
                    input.update(cx, |input, cx| input.set_text(path.to_string_lossy(), cx));
                }
                this.field_changed(i, cx);
            });
        })
        .detach();
    }

    pub(super) fn render_widgets(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.widgets().sync(cx);
        let problem = self.widgets().problem(cx);
        let menus = self.widgets().menus.view();
        let visible = self.widgets().visible();
        let mut column =
            div().id("surface_widgets").flex().flex_col().size_full().min_h_0().overflow_y_scroll().p(px(12.0));
        for i in visible {
            let element = self.widget(i, problem.as_deref(), &menus, p, window, cx);
            column = column.child(element);
            let f = &self.widgets().fields[i];
            let error = (f.enabled && !f.error.is_empty()).then(|| f.error.clone());
            match error {
                Some(error) => {
                    column =
                        column.child(controls::help_text(error, p).mt(px(4.0)).text_color(controls::error_color(p)))
                }
                None if !f.def.hint.is_empty() => {
                    column = column.child(controls::help_text(f.def.hint.clone(), p).mt(px(4.0)))
                }
                None => {}
            }
        }
        column.into_any_element()
    }

    fn widget(
        &mut self,
        i: usize,
        problem: Option<&str>,
        menus: &crate::widgets::dropdown::OpenMenu,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let advanced_open = self.widgets().advanced_open;
        let f = &self.widgets().fields[i];
        let (kind, enabled, label) = (f.def.kind, f.enabled, f.def.label.clone());
        let label = if f.def.required { format!("{label} *") } else { label };
        match &f.control {
            Control::Plain => match kind {
                CONTROL_NOTE => div().mt(px(10.0)).text_color(p.text_secondary).child(label).into_any_element(),
                CONTROL_HEADING => div().mt(px(16.0)).font_weight(FontWeight::SEMIBOLD).child(label).into_any_element(),
                CONTROL_BUTTON => {
                    let on = enabled && problem.is_none();
                    let tip = problem.map(str::to_owned).filter(|_| enabled);
                    let button = widgets::button(("surface_button", i), label, p)
                        .passive()
                        .when(!on, |b| b.opacity(0.5))
                        .when_some(tip, |b, tip| b.tooltip(Tooltip::text(tip)))
                        .on_click(cx.listener(move |this, _, _, cx| this.press(i, cx)));
                    div().mt(px(10.0)).flex().child(button).into_any_element()
                }
                _ => {
                    let title = if f.def.label.is_empty() { t("Advanced").to_owned() } else { f.def.label.clone() };
                    let chevron = if advanced_open { "▾" } else { "▸" };
                    controls::link(("surface_advanced", i), format!("{chevron}  {title}"), p)
                        .mt(px(14.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let pane = this.widgets();
                            pane.advanced_open = !pane.advanced_open;
                            cx.notify();
                        }))
                        .into_any_element()
                }
            },
            Control::Check(on) => {
                let on = *on;
                let check = widgets::checkbox(("surface_check", i), on, label, p);
                let check = if enabled {
                    check.on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Field { control: Control::Check(c), .. }) = this.widgets().fields.get_mut(i) {
                            *c = !on;
                        }
                        this.field_changed(i, cx);
                    }))
                } else {
                    check.passive().opacity(0.5)
                };
                div().mt(px(10.0)).child(check).into_any_element()
            }
            Control::Choice(current) => {
                let current = *current;
                let shown = f.def.choices.get(current).map(|(_, l)| l.clone()).unwrap_or_default();
                let options: Vec<(usize, SharedString)> =
                    f.def.choices.iter().enumerate().map(|(i, (_, l))| (i, l.clone().into())).collect();
                let entity = cx.entity().downgrade();
                let control = dropdown(
                    menus,
                    format!("surface-choice-{i}"),
                    shown,
                    CHOICE_WIDTH,
                    p,
                    |v: &mut SurfaceView| &mut v.widgets().menus,
                    move |_| {
                        let entity = entity.clone();
                        choice_entries(&options, current, move |chosen, _, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                if let Some(Field { control: Control::Choice(c), .. }) =
                                    this.widgets().fields.get_mut(i)
                                {
                                    *c = chosen;
                                }
                                this.field_changed(i, cx);
                            });
                        })
                    },
                    cx,
                );
                let control = if enabled { control } else { div().opacity(0.5).child(control).into_any_element() };
                labeled(&label, control)
            }
            Control::Area(area) => {
                let focused = area.focus_handle(cx).is_focused(window);
                let editor = kind == CONTROL_EDITOR;
                let frame = div()
                    .relative()
                    .when(editor, |d| d.flex_1().min_h(px(m::SURFACE_EDITOR_MIN_HEIGHT)))
                    .when(!editor, |d| d.h(px(m::PLUGIN_FORM_AREA_HEIGHT)))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .bg(p.content)
                    .border_1()
                    .border_color(mix(p.divider, p.text, 0.15))
                    .overflow_hidden()
                    .when(focused, |d| d.border_b_2().border_color(p.accent))
                    .when(!enabled, |d| d.opacity(0.6))
                    .child(area.clone());
                if editor {
                    // The editor takes the height left: its label and frame grow, not only a box around them.
                    div()
                        .mt(px(10.0))
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(m::SURFACE_EDITOR_MIN_HEIGHT))
                        .child(div().mb(px(4.0)).child(label))
                        .child(frame)
                        .into_any_element()
                } else {
                    labeled(&label, frame.into_any_element())
                }
            }
            Control::Line(input) => {
                let input = input.clone();
                let revealed = f.revealed;
                let mut row =
                    div().flex().items_center().gap(px(6.0)).child(widgets::text_field(&input, p, window, cx).flex_1());
                if kind == CONTROL_PASSWORD {
                    let text = if revealed { t("Hide") } else { t("Show") };
                    row = row.child(controls::small_button(("surface_reveal", i), text, enabled, p).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let field = &mut this.widgets().fields[i];
                            field.revealed = !field.revealed;
                            let masked = !field.revealed;
                            if let Control::Line(input) = &field.control {
                                input.update(cx, |input, cx| {
                                    input.masked = masked;
                                    cx.notify();
                                });
                            }
                            cx.notify();
                        }),
                    ));
                }
                if matches!(kind, CONTROL_FILE | CONTROL_FOLDER) && enabled {
                    let folder = kind == CONTROL_FOLDER;
                    row = row.child(
                        widgets::button(("surface_browse", i), t("Browse …"), p)
                            .passive()
                            .on_click(cx.listener(move |this, _, _, cx| this.browse(i, folder, cx))),
                    );
                }
                let row = if enabled { row } else { row.opacity(0.6) };
                labeled(&label, row.into_any_element())
            }
        }
    }
}

/// A control with its label above it.
fn labeled(label: &str, control: AnyElement) -> AnyElement {
    div()
        .mt(px(10.0))
        .flex()
        .flex_col()
        .child(div().mb(px(4.0)).child(label.to_owned()))
        .child(control)
        .into_any_element()
}

/// A one-line field (field `i`).
fn line(
    i: usize,
    def: &FormField,
    value: &str,
    window: &mut Window,
    cx: &mut Context<SurfaceView>,
) -> Entity<TextInput> {
    let input = cx.new(|cx| {
        let mut input = TextInput::new(window, cx).with_placeholder(def.placeholder.clone());
        if def.kind == CONTROL_PASSWORD {
            input.make_secret();
        }
        input.set_text(value.to_owned(), cx);
        input
    });
    cx.subscribe(&input, move |this, _, e: &InputEvent, cx| {
        if matches!(e, InputEvent::Changed) {
            this.field_changed(i, cx);
        }
    })
    .detach();
    input
}

/// A field of several lines or the editor (field `i`).
fn area(i: usize, value: &str, cx: &mut Context<SurfaceView>) -> Entity<TextArea> {
    let area = cx.new(|cx| {
        let mut area = TextArea::new(value.to_owned(), cx);
        area.set_read_only(false, cx);
        area
    });
    cx.subscribe(&area, move |this, _, _: &AreaEvent, cx| this.field_changed(i, cx)).detach();
    area
}
