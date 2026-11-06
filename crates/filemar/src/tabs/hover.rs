//! The tab preview: a card under a hovered tab (like the browsers' hover cards) with the folder's name and path,
//! its group, and – once the tab's folder was read – the item count and the first items in the tab's order.

use super::{Tab, Tabs, menu};
use crate::theme::Palette;
use egui::{Response, RichText};
use filemar_core::i18n::t;

/// Items listed on the card.
const PREVIEW_ITEMS: usize = 8;
const CARD_WIDTH: f32 = 280.0;

/// Shows the preview card of `tab` while `resp` (the tab) is hovered.
pub(super) fn card(resp: Response, tab: &Tab, tabs: &Tabs, p: &Palette) {
    resp.on_hover_ui(|ui| {
        ui.set_width(CARD_WIDTH);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(tab.title()).strong().color(p.text));
        ui.label(RichText::new(tab.path.to_string_lossy()).small().color(p.text_secondary));
        if let Some(group) = tab.group.as_deref().and_then(|g| tabs.group(g)) {
            let name = menu::group_label(&group.name);
            ui.label(RichText::new(format!("●  {name}")).small().color(menu::rgb(group.color)));
        }
        if tab.pinned {
            ui.label(RichText::new(t("Pinned tab")).small().color(p.text_secondary));
        }
        if let Some(session) = tab.terms.active_session().filter(|_| tab.terms.shell_tab) {
            ui.label(RichText::new(session.title()).small().color(p.text_secondary));
            return;
        }
        let Some(list) = tab.list.as_ref() else {
            ui.label(RichText::new(t("Not opened yet")).small().italics().color(p.text_secondary));
            return;
        };
        if list.is_loading() {
            ui.label(RichText::new(t("Loading …")).small().color(p.text_secondary));
            return;
        }
        ui.separator();
        let (count, items) = list.preview_items(PREVIEW_ITEMS);
        if count == 0 {
            ui.label(RichText::new(t("This folder is empty.")).small().color(p.text_secondary));
            return;
        }
        for (name, dir) in items {
            let mut job = egui::text::LayoutJob::default();
            let font = egui::TextStyle::Small.resolve(ui.style());
            job.append(name, 0.0, egui::TextFormat::simple(font.clone(), p.text));
            if dir {
                // Folders end with a separator, like `ls -F`.
                job.append(std::path::MAIN_SEPARATOR_STR, 0.0, egui::TextFormat::simple(font, p.text_secondary));
            }
            job.wrap = egui::text::TextWrapping::truncate_at_width(CARD_WIDTH);
            ui.label(job);
        }
        if count > PREVIEW_ITEMS {
            let more = filemar_core::tf!("… and {} more", count - PREVIEW_ITEMS);
            ui.label(RichText::new(more).small().color(p.text_secondary));
        }
        let total = if count == 1 { t("1 item").to_owned() } else { filemar_core::tf!("{} items", count) };
        ui.label(RichText::new(total).small().strong().color(p.text_secondary));
    });
}
