//! Settings → Cloud, rsync: the program (empty: looked up in the `PATH` and, on Windows, where cwRsync and MSYS2
//! install it), its version or "not found" with where to get it, and the sync pairs with Add, Edit and Remove
//! (the window's pair dialog and question, [`SyncHost`]; the settings open again afterwards) and a switch each that
//! shows the pair in the navigation pane.

use super::dialog::{SettingsDialog, SettingsEvent};
use super::hosts::SyncHost;
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::network::NetworkMonitor;
use crate::widgets::controls::{help_text, small_button, switch};
use crate::widgets::modal;
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::cloud::{CloudSectionEntry, RsyncProgram};
use filemar_core::settings::Settings;
use filemar_i18n::t;
use filemar_ui_base::theme::Tone;
use gpui::{
    AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::rc::Rc;

pub(crate) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    r.section(t("prefs.rsync"));
    let repaint = NetworkMonitor::get(cx).repaint();
    let found = crate::sync::rsync(&s.tools.cloud.rsync.program, &repaint, cx);
    let label = t("prefs.rsync_program");
    if r.visible(&[label, t("prefs.rsync_program_help"), "rsync"]) {
        let field = program_field(d, s, window, cx);
        let p = r.p();
        let status = match &found {
            None => help_text(t("prefs.checking"), p),
            Some(f) => match (&f.program, &f.version) {
                (Some(program), Some(version)) => help_text(format!("{version}\n{}", program.display()), p),
                _ => {
                    let get = t(filemar_platform::current().capabilities().os.rsync_source());
                    help_text(format!("{}\n{get}", t("cloud.rsync_missing")), p).text_color(Tone::Error.color(p))
                }
            },
        };
        r.setting_below(label, t("prefs.rsync_program_help"), text_field(&field, p, window, cx));
        r.add(status);
        r.end_row();
    }
    let Some(host) = d.hosts().sync.clone() else { return };
    let titles: Vec<String> = s.tools.cloud.rsync.pairs.iter().map(|p| p.title()).collect();
    let mut texts: Vec<&str> = titles.iter().map(String::as_str).collect();
    let show_label = t("prefs.rsync_show_in_pane");
    texts.extend([t("prefs.rsync_pairs"), t("cloud.add_pair"), show_label]);
    if !r.visible(&texts) {
        return;
    }
    let p = r.p();
    for (i, pair) in s.tools.cloud.rsync.pairs.iter().enumerate() {
        let (edit_host, remove_host) = (host.clone(), host.clone());
        let id = pair.id;
        let edit = small_button(("pair-edit", i), t("cloud.edit"), true, p)
            .on_click(move |_, window, cx| edit_host.edit(Some(id), window, cx));
        let remove = small_button(("pair-remove", i), t("cloud.remove"), true, p)
            .on_click(move |_, window, cx| remove_host.remove(id, window, cx));
        r.setting(&pair.title(), &pair.route().to_string(), div().flex().gap(px(8.0)).child(edit).child(remove));
        let entry = CloudSectionEntry::Pair(id);
        let shown = s.tools.cloud.is_shown(&entry);
        let show = switch(("pair-shown", i), shown, true, p)
            .on_click(move |_, _, cx| SettingsStore::update(cx, |s| s.tools.cloud.set_entry_hidden(&entry, shown)));
        r.setting_under(show_label, "", show);
    }
    if s.tools.cloud.rsync.pairs.is_empty() {
        r.add(help_text(t("prefs.rsync_no_pairs"), p));
    }
    let add_host: Rc<dyn SyncHost> = host;
    let can = found.as_ref().is_some_and(|f| f.program.is_some());
    let add = small_button("pair-add", t("cloud.add_pair"), can, p);
    let add = if can { add.on_click(move |_, window, cx| add_host.edit(None, window, cx)) } else { add };
    r.add(div().child(add));
    r.end_row();
}

fn program_field(
    d: &mut SettingsDialog,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Entity<TextInput> {
    if let Some((field, _)) = &d.parts().fields.rsync_program {
        return field.clone();
    }
    let field = cx.new(|cx| {
        TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(t("prefs.rsync_program_placeholder"))
    });
    field.update(cx, |f, cx| f.set_text(s.tools.cloud.rsync.program.to_string(), cx));
    let sub = cx.subscribe(&field, |d, field, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            let program = RsyncProgram::parse(field.read(cx).text());
            d.change_typed(cx, |s| s.tools.cloud.rsync.program = program);
        }
        InputEvent::Cancel => cx.emit(SettingsEvent::Close),
        _ => {}
    });
    d.parts_mut().fields.rsync_program = Some((field.clone(), sub));
    field
}
