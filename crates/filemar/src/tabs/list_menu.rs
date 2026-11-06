//! "List all tabs" (Firefox/Chrome): a button at the right end of the tab bar whose menu lists every tab of the
//! window – with its group color – so tabs scrolled out of the bar stay one click away. Click shows the tab, middle
//! click closes it.

use super::Tabs;
use super::menu::{TabCmd, rgb};
use crate::theme::{self, Palette, metrics as m};
use egui::text::LayoutJob;
use egui::{Color32, Rect, Sense, Stroke, TextFormat, TextStyle, Ui, vec2};

pub(super) fn button(ui: &mut Ui, rect: Rect, tabs: &mut Tabs, p: &Palette, cmds: &mut Vec<TabCmd>) {
    let rect = Rect::from_center_size(
        rect.center() + vec2(0.0, m::TAB_TOP_GAP / 2.0),
        vec2(m::NEW_TAB_BUTTON, m::NEW_TAB_BUTTON),
    );
    let resp = ui.interact(rect, ui.scope_id().with("tab_list"), Sense::click());
    let fill = match (resp.is_pointer_button_down_on(), resp.hovered()) {
        (true, _) => theme::mix(p.window, p.text, 0.05),
        (false, true) => theme::mix(p.window, p.text, 0.09),
        _ => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
    let c = rect.center();
    let stroke = Stroke::new(1.2, p.text_secondary);
    ui.painter().line_segment([c + vec2(-4.5, -2.0), c + vec2(0.0, 2.5)], stroke);
    ui.painter().line_segment([c + vec2(0.0, 2.5), c + vec2(4.5, -2.0)], stroke);
    if std::mem::take(&mut tabs.bar.open_list) {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
    }
    let font = TextStyle::Body.resolve(ui.style());
    egui::Popup::menu(&resp).width(320.0).show(|ui| {
        ui.set_min_width(300.0);
        egui::ScrollArea::vertical().max_height(520.0).auto_shrink([false, true]).show(ui, |ui| {
            for (i, tab) in tabs.tabs.iter().enumerate() {
                let mut job = LayoutJob::default();
                let group = tab.group.as_deref().and_then(|g| tabs.group(g));
                if let Some(g) = group {
                    job.append("●  ", 0.0, TextFormat::simple(font.clone(), rgb(g.color)));
                }
                job.append(&tab.title(), 0.0, TextFormat::simple(font.clone(), p.text));
                let r = ui.add(egui::Button::selectable(i == tabs.active, job));
                if r.clicked() {
                    cmds.push(TabCmd::Activate(i));
                    ui.close();
                } else if r.middle_clicked() {
                    cmds.push(TabCmd::Close(i));
                }
                r.on_hover_text(tab.path.to_string_lossy());
            }
        });
    });
    let tip = match crate::commands::Command::get(crate::commands::Cmd::ListAllTabs).shortcut_label() {
        Some(s) => format!("{}  {s}", filemar_core::i18n::t("List all tabs")),
        None => filemar_core::i18n::t("List all tabs").to_owned(),
    };
    resp.on_hover_text(tip);
}
