//! A plugin's form (API 0.9), part of [`PluginDialog`]: the fields it describes, drawn by filemar – text,
//! password (masked, "Show" reveals it), several lines, number, check box, drop-down, file or folder path with
//! Browse, notes, headings and an "Advanced" expander that remembers whether it is open. Labels stand above their
//! fields; the fields scroll when the form is taller than the window allows.

use super::plugin_dialog::PluginDialog;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::dropdown::{DropdownSlot, choice_entries, dropdown};
use crate::widgets::text_area::TextArea;
use crate::widgets::{self, InputEvent, TextInput, controls, scroll};
use filemar_core::i18n::t;
use filemar_plugin_api::abi::{
    FIELD_ADVANCED, FIELD_CHECK, FIELD_CHOICE, FIELD_FILE, FIELD_FOLDER, FIELD_HEADING, FIELD_MULTILINE, FIELD_NOTE,
    FIELD_PASSWORD,
};
use filemar_plugin_host::client::FormField;
use gpui::{
    AnyElement, App, AppContext as _, BorrowAppContext as _, Context, Div, Entity, FocusHandle, Focusable as _,
    FontWeight, IntoElement, ParentElement as _, PathPromptOptions, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

/// What the user edits a field with.
enum Control {
    Line(Entity<TextInput>),
    Area(Entity<TextArea>),
    Check(bool),
    /// The index of the chosen entry.
    Choice(usize),
    /// Notes, headings and the expander.
    Label,
}

struct Field {
    def: FormField,
    control: Control,
    /// A password shown in clear text ("Show").
    revealed: bool,
}

pub struct Form {
    fields: Vec<Field>,
    /// Whether the expander is open, and the key it is remembered under.
    advanced_open: bool,
    advanced_key: String,
    pub(super) menus: DropdownSlot,
    /// The fields scroll when the form is taller than [`m::PLUGIN_FORM_MAX_HEIGHT`].
    scroll: ScrollHandle,
}

impl Form {
    /// The fields of a form shown by `plugin` under `title`.
    pub fn new(
        fields: Vec<FormField>,
        plugin: &str,
        title: &str,
        window: &mut Window,
        cx: &mut Context<PluginDialog>,
    ) -> Form {
        let advanced_key = format!("{plugin}/{title}");
        let advanced_open = Shared::get(cx).settings.plugin_forms_advanced.contains(&advanced_key);
        let fields = fields
            .into_iter()
            .map(|def| {
                let control = match def.kind {
                    FIELD_NOTE | FIELD_HEADING | FIELD_ADVANCED => Control::Label,
                    FIELD_CHECK => Control::Check(def.value == "true"),
                    FIELD_CHOICE => Control::Choice(def.choices.iter().position(|(v, _)| *v == def.value).unwrap_or(0)),
                    FIELD_MULTILINE => Control::Area(cx.new(|cx| {
                        let mut area = TextArea::new(def.value.clone(), cx);
                        area.set_read_only(!def.enabled, cx);
                        area.tab_moves_focus = true;
                        area
                    })),
                    _ => Control::Line(line(&def, window, cx)),
                };
                Field { def, control, revealed: false }
            })
            .collect();
        Form { fields, advanced_open, advanced_key, menus: DropdownSlot::default(), scroll: ScrollHandle::new() }
    }

    /// The number of fields.
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// The focus a form starts with: its first field that takes text.
    pub fn first_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.visible().map(|i| &self.fields[i]).find_map(|f| match &f.control {
            Control::Line(input) if f.def.enabled => Some(input.read(cx).focus_handle(cx)),
            Control::Area(area) if f.def.enabled => Some(area.read(cx).focus_handle(cx)),
            _ => None,
        })
    }

    /// The indices of the fields shown now: those after the expander only while it is open.
    fn visible(&self) -> impl Iterator<Item = usize> + '_ {
        let open = self.advanced_open;
        let mut past = false;
        self.fields.iter().enumerate().filter_map(move |(i, f)| {
            let shown = !past || open;
            past |= f.def.kind == FIELD_ADVANCED;
            shown.then_some(i)
        })
    }

    /// Every field's id and value (also the hidden and the disabled ones).
    pub fn values(&self, cx: &App) -> Vec<(String, String)> {
        self.fields
            .iter()
            .filter_map(|f| {
                let value = match &f.control {
                    Control::Line(input) => input.read(cx).text().to_owned(),
                    Control::Area(area) => area.read(cx).text().to_owned(),
                    Control::Check(on) => on.to_string(),
                    Control::Choice(i) => f.def.choices.get(*i).map(|(v, _)| v.clone()).unwrap_or_default(),
                    Control::Label => return None,
                };
                Some((f.def.id.clone(), value))
            })
            .collect()
    }

    fn toggle_advanced(&mut self, cx: &mut App) {
        self.advanced_open = !self.advanced_open;
        let (key, open) = (self.advanced_key.clone(), self.advanced_open);
        cx.update_global::<Shared, _>(|s, _| {
            let changed = if open {
                s.settings.plugin_forms_advanced.insert(key)
            } else {
                s.settings.plugin_forms_advanced.remove(&key)
            };
            if changed {
                s.save_settings();
            }
        });
    }
}

/// A one-line field; Enter answers with the default button, Esc cancels.
fn line(def: &FormField, window: &mut Window, cx: &mut Context<PluginDialog>) -> Entity<TextInput> {
    let input = cx.new(|cx| {
        let mut input = TextInput::new(window, cx).with_placeholder(def.placeholder.clone());
        input.masked = def.kind == FIELD_PASSWORD;
        input.set_text(def.value.clone(), cx);
        input
    });
    cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
        InputEvent::Submit => this.answer(Some(0), cx),
        InputEvent::Cancel => this.answer(None, cx),
        _ => {}
    })
    .detach();
    input
}

/// The form of `this` (only called for dialogs that have one).
fn form(this: &mut PluginDialog) -> &mut Form {
    this.form.as_mut().expect("a form dialog has a form")
}

/// Asks for a file or folder and puts the chosen path into field `i`.
fn browse(i: usize, folder: bool, cx: &mut Context<PluginDialog>) {
    let options = PathPromptOptions { files: !folder, directories: folder, multiple: false, prompt: None };
    let chosen = cx.prompt_for_paths(options);
    cx.spawn(async move |this, cx| {
        let Ok(Ok(Some(paths))) = chosen.await else { return };
        let Some(path) = paths.into_iter().next() else { return };
        let _ = this.update(cx, |this, cx| {
            if let Some(Control::Line(input)) = form(this).fields.get(i).map(|f| &f.control) {
                input.update(cx, |input, cx| input.set_text(path.to_string_lossy(), cx));
            }
            cx.notify();
        });
    })
    .detach();
}

/// The look of a text field that cannot be changed.
fn static_field(text: String, p: &Palette) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(m::CONTROL_HEIGHT))
        .px(px(10.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .border_1()
        .border_color(mix(p.divider, p.text, 0.1))
        .text_color(p.text_tertiary)
        .overflow_hidden()
        .whitespace_nowrap()
        .child(text)
}

/// Draws the fields of `this`'s form.
pub fn render(this: &mut PluginDialog, p: &Palette, window: &mut Window, cx: &mut Context<PluginDialog>) -> AnyElement {
    let menus = form(this).menus.view();
    let f = form(this);
    let mut column = div().flex().flex_col();
    let visible: Vec<usize> = f.visible().collect();
    for i in visible {
        let field = &f.fields[i];
        let def = &field.def;
        let label = if def.required { format!("{} *", def.label) } else { def.label.clone() };
        let element: AnyElement = match (&field.control, def.kind) {
            (Control::Label, FIELD_NOTE) => {
                div().mt(px(10.0)).text_color(p.text_secondary).child(label).into_any_element()
            }
            (Control::Label, FIELD_HEADING) => {
                div().mt(px(16.0)).font_weight(FontWeight::SEMIBOLD).child(label).into_any_element()
            }
            (Control::Label, _) => {
                let open = f.advanced_open;
                let title = if def.label.is_empty() { t("Advanced").to_owned() } else { def.label.clone() };
                let chevron = if open { "▾" } else { "▸" };
                controls::link(("form_advanced", i), format!("{chevron}  {title}"), p)
                    .mt(px(14.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        form(this).toggle_advanced(cx);
                        cx.notify();
                    }))
                    .into_any_element()
            }
            (Control::Check(on), _) => {
                let on = *on;
                let check = widgets::checkbox(("form_check", i), on, label, p);
                let check = if def.enabled {
                    check.on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Field { control: Control::Check(c), .. }) = form(this).fields.get_mut(i) {
                            *c = !on;
                        }
                        cx.notify();
                    }))
                } else {
                    check.passive().opacity(0.5)
                };
                div().mt(px(10.0)).child(check).into_any_element()
            }
            (Control::Choice(current), _) => {
                let current = *current;
                let shown = def.choices.get(current).map(|(_, l)| l.clone()).unwrap_or_default();
                let control = if def.enabled {
                    let options: Vec<(usize, SharedString)> =
                        def.choices.iter().enumerate().map(|(i, (_, l))| (i, l.clone().into())).collect();
                    let entity = cx.entity().downgrade();
                    dropdown(
                        &menus,
                        format!("form-choice-{i}"),
                        shown,
                        m::PLUGIN_FORM_WIDTH - 2.0 * m::DIALOG_PADDING as f32,
                        p,
                        |d: &mut PluginDialog| &mut form(d).menus,
                        move |_| {
                            let entity = entity.clone();
                            choice_entries(&options, current, move |chosen, _, cx| {
                                let _ = entity.update(cx, |this, cx| {
                                    if let Some(Field { control: Control::Choice(c), .. }) =
                                        form(this).fields.get_mut(i)
                                    {
                                        *c = chosen;
                                    }
                                    cx.notify();
                                });
                            })
                        },
                        cx,
                    )
                } else {
                    static_field(shown, p).into_any_element()
                };
                labeled(&label, control)
            }
            (Control::Area(area), _) => {
                let focused = area.focus_handle(cx).is_focused(window);
                let empty = area.read(cx).text().is_empty();
                let placeholder = (empty && !def.placeholder.is_empty()).then(|| def.placeholder.clone());
                let frame = div()
                    .relative()
                    .h(px(m::PLUGIN_FORM_AREA_HEIGHT))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .bg(p.content)
                    .border_1()
                    .border_color(mix(p.divider, p.text, 0.15))
                    .overflow_hidden()
                    .when(focused, |d| d.border_b_2().border_color(p.accent))
                    .when(!def.enabled, |d| d.opacity(0.6))
                    .child(area.clone())
                    .when_some(placeholder, |d, text| {
                        d.child(div().absolute().top(px(6.0)).left(px(8.0)).text_color(p.text_tertiary).child(text))
                    });
                labeled(&label, frame.into_any_element())
            }
            (Control::Line(input), kind) => {
                let control = if def.enabled {
                    let mut row = div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(widgets::text_field(input, p, window, cx).flex_1());
                    if kind == FIELD_PASSWORD {
                        let text = if field.revealed { t("Hide") } else { t("Show") };
                        row = row.child(controls::small_button(("form_reveal", i), text, true, p).on_click(
                            cx.listener(move |this, _, _, cx| {
                                let field = &mut form(this).fields[i];
                                field.revealed = !field.revealed;
                                if let Control::Line(input) = &field.control {
                                    let masked = !field.revealed;
                                    input.update(cx, |input, cx| {
                                        input.masked = masked;
                                        cx.notify();
                                    });
                                }
                                cx.notify();
                            }),
                        ));
                    }
                    if matches!(kind, FIELD_FILE | FIELD_FOLDER) {
                        let folder = kind == FIELD_FOLDER;
                        row = row.child(
                            widgets::button(("form_browse", i), t("Browse …"), p)
                                .on_click(cx.listener(move |_, _, _, cx| browse(i, folder, cx))),
                        );
                    }
                    row.into_any_element()
                } else {
                    let text = input.read(cx).text();
                    let text =
                        if kind == FIELD_PASSWORD { "•".repeat(text.chars().count()) } else { text.to_owned() };
                    static_field(text, p).into_any_element()
                };
                labeled(&label, control)
            }
        };
        column = column.child(element);
        if !def.hint.is_empty() {
            column = column.child(controls::help_text(def.hint.clone(), p).mt(px(4.0)));
        }
    }
    // Room on the right for the overlay scroll bar.
    let fields = scroll::scroll_y("plugin_form_fields", &f.scroll).max_h(px(m::PLUGIN_FORM_MAX_HEIGHT)).pr(px(10.0));
    div()
        .relative()
        .mt(px(4.0))
        .mr(px(-10.0))
        .child(fields.child(column))
        .children(scroll::scrollbar(&f.scroll, p))
        .into_any_element()
}

/// A field with its label above it.
fn labeled(label: &str, control: AnyElement) -> AnyElement {
    div().mt(px(10.0)).child(div().mb(px(4.0)).child(label.to_owned())).child(control).into_any_element()
}
