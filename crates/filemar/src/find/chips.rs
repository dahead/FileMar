//! Quick filter chips below the navigation bar: kind, size, date modified and file type. An inactive chip opens its
//! choices; an active one shows the choice in the accent color and has its own remove button. The summary at the
//! right end says what the list shows ("12 of 340 items", "Searching … 120 results") with Stop while searching.

use super::{FindUi, chevron, cross, hover_fill, summary};
use crate::list::FileList;
use crate::theme::{self, Palette, metrics as m};
use egui::{Align2, Rect, Sense, Stroke, Ui, pos2, vec2};
use filemar_core::i18n::t;
use filemar_core::listing::filter::{Age, Kind, MinSize};
use filemar_core::settings::Settings;

const KINDS: [(Kind, &str); 3] = [(Kind::Any, "Any"), (Kind::Files, "Files only"), (Kind::Folders, "Folders only")];
const SIZES: [(MinSize, &str); 4] = [
    (MinSize::Any, "Any size"),
    (MinSize::OneMb, "At least 1 MB"),
    (MinSize::HundredMb, "At least 100 MB"),
    (MinSize::OneGb, "At least 1 GB"),
];
const AGES: [(Age, &str); 5] = [
    (Age::Any, "Any time"),
    (Age::Today, "Today"),
    (Age::ThisWeek, "This week"),
    (Age::ThisMonth, "This month"),
    (Age::ThisYear, "This year"),
];

fn label_of<T: PartialEq + Copy>(table: &[(T, &'static str)], value: T) -> &'static str {
    table.iter().find(|(v, _)| *v == value).map_or("", |&(_, l)| t(l))
}

/// Text of the active date chip.
fn age_chip(age: Age) -> &'static str {
    match age {
        Age::Any => "",
        Age::Today => t("Modified: today"),
        Age::ThisWeek => t("Modified: this week"),
        Age::ThisMonth => t("Modified: this month"),
        Age::ThisYear => t("Modified: this year"),
    }
}

/// Tooltip of the remove button of the chip `name`.
fn remove_tip(name: &str) -> &'static str {
    match name {
        "Kind" => t("Remove the kind filter"),
        "Size" => t("Remove the size filter"),
        "Date modified" => t("Remove the date modified filter"),
        _ => t("Remove the type filter"),
    }
}

/// What a chip asks for.
enum ChipAction {
    Open,
    Remove,
}

/// Draws the chips bar into the panel `ui`.
pub fn chips_bar(ui: &mut Ui, list: &mut FileList, state: &mut FindUi, settings: &Settings) {
    let p = theme::palette(settings.theme, ui);
    let rect = ui.max_rect();
    state.bar_hovered = ui.rect_contains_pointer(rect);
    let mut quick = list.find().quick.clone();
    let mut x = rect.left() + 12.0;
    let cy = rect.center().y;

    let kind_label = filemar_core::tf!("Kind: {}", label_of(&KINDS, quick.kind));
    let kind = chip(ui, &mut x, cy, "Kind", &kind_label, quick.kind != Kind::Any, p);
    menu(&kind, |ui| {
        for (value, label) in KINDS {
            if ui.add(egui::Button::selectable(quick.kind == value, t(label))).clicked() {
                quick.kind = value;
                ui.close();
            }
        }
    });
    if let Some(ChipAction::Remove) = kind.1 {
        quick.kind = Kind::Any;
    }

    let size_label = label_of(&SIZES, quick.min_size).replace(t("At least"), "≥");
    let size = chip(ui, &mut x, cy, "Size", &size_label, quick.min_size != MinSize::Any, p);
    menu(&size, |ui| {
        for (value, label) in SIZES {
            if ui.add(egui::Button::selectable(quick.min_size == value, t(label))).clicked() {
                quick.min_size = value;
                ui.close();
            }
        }
    });
    if let Some(ChipAction::Remove) = size.1 {
        quick.min_size = MinSize::Any;
    }

    let age_label = age_chip(quick.age);
    let age = chip(ui, &mut x, cy, "Date modified", age_label, quick.age != Age::Any, p);
    menu(&age, |ui| {
        for (value, label) in AGES {
            if ui.add(egui::Button::selectable(quick.age == value, t(label))).clicked() {
                quick.age = value;
                ui.close();
            }
        }
    });
    if let Some(ChipAction::Remove) = age.1 {
        quick.age = Age::Any;
    }

    let type_label = quick.extension.as_ref().map(|e| filemar_core::tf!("Type: .{}", e)).unwrap_or_default();
    let ext = chip(ui, &mut x, cy, "Type", &type_label, quick.extension.is_some(), p);
    if egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&ext.0)) || ext.0.clicked() {
        let top = list.top_extensions();
        menu(&ext, |ui| {
            if ui.add(egui::Button::selectable(quick.extension.is_none(), t("Any type"))).clicked() {
                quick.extension = None;
                ui.close();
            }
            if top.is_empty() {
                ui.label(egui::RichText::new(t("No files here")).weak());
            }
            for (e, count) in &top {
                let selected = quick.extension.as_deref() == Some(e.as_str());
                if ui.add(egui::Button::selectable(selected, format!(".{e}   ({count})"))).clicked() {
                    quick.extension = Some(e.clone());
                    ui.close();
                }
            }
        });
    }
    if let Some(ChipAction::Remove) = ext.1 {
        quick.extension = None;
    }
    list.set_quick(quick);

    // Right end: summary and Stop.
    let mut right = rect.right() - 12.0;
    if list.is_search_running() {
        let stop =
            Rect::from_min_max(pos2(right - 56.0, cy - m::CHIP_HEIGHT / 2.0), pos2(right, cy + m::CHIP_HEIGHT / 2.0));
        let resp = ui.interact(stop, ui.scope_id().with("stop_search"), Sense::click());
        frame(ui, stop, &resp, false, p);
        let font = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().text(stop.center(), Align2::CENTER_CENTER, t("Stop"), font, p.text);
        if resp.on_hover_text(t("Stop searching (the results found so far stay)")).clicked() {
            list.stop_search();
        }
        right = stop.left() - 10.0;
    }
    let mut text = String::new();
    summary(list, &mut text);
    if !text.is_empty() && right > x + 40.0 {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let clip = Rect::from_x_y_ranges(x..=right, rect.y_range());
        ui.painter().with_clip_rect(clip).text(pos2(right, cy), Align2::RIGHT_CENTER, text, font, p.text_secondary);
    }
}

/// A chip at `x`; returns its response and what was clicked. Inactive chips show `name` with a chevron, active ones
/// `value` with a remove button.
fn chip(
    ui: &mut Ui,
    x: &mut f32,
    cy: f32,
    name: &'static str,
    value: &str,
    active: bool,
    p: &Palette,
) -> (egui::Response, Option<ChipAction>) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text = if active { value } else { t(name) };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, if active { p.accent } else { p.text });
    let tail = 22.0;
    let width = galley.size().x + 12.0 + tail;
    let rect = Rect::from_min_size(pos2(*x, cy - m::CHIP_HEIGHT / 2.0), vec2(width, m::CHIP_HEIGHT));
    *x = rect.right() + 6.0;
    let resp = ui.interact(rect, ui.scope_id().with(("chip", name)), Sense::click());
    frame(ui, rect, &resp, active, p);
    ui.painter().galley(pos2(rect.left() + 10.0, cy - galley.size().y / 2.0), galley, p.text);
    let tail_rect = Rect::from_min_max(pos2(rect.right() - tail, rect.top()), rect.max);
    let mut action = resp.clicked().then_some(ChipAction::Open);
    if active {
        let remove = ui.interact(tail_rect.shrink(2.0), ui.scope_id().with(("chip_x", name)), Sense::click());
        hover_fill(ui, tail_rect.shrink(3.0), &remove, p);
        cross(ui, tail_rect.center(), if remove.hovered() { p.text } else { p.accent });
        if remove.on_hover_text(remove_tip(name)).clicked() {
            action = Some(ChipAction::Remove);
        }
    } else {
        chevron(ui, tail_rect.center() - vec2(2.0, 0.0), p.text_secondary);
    }
    (resp, action)
}

fn frame(ui: &Ui, rect: Rect, resp: &egui::Response, active: bool, p: &Palette) {
    let base = if active { theme::mix(p.layer, p.accent, 0.14) } else { p.layer };
    let fill = if resp.is_pointer_button_down_on() {
        theme::mix(base, p.text, 0.12)
    } else if resp.hovered() {
        theme::mix(base, p.text, 0.06)
    } else {
        base
    };
    let border = if active { theme::mix(p.layer, p.accent, 0.6) } else { p.divider };
    ui.painter().rect_filled(rect, m::CHIP_HEIGHT / 2.0, fill);
    ui.painter().rect_stroke(rect, m::CHIP_HEIGHT / 2.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
}

fn menu(chip: &(egui::Response, Option<ChipAction>), contents: impl FnOnce(&mut Ui)) {
    egui::Popup::menu(&chip.0).width(200.0).show(contents);
}
