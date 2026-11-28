//! Settings → Cloud, rsync: the program (empty: looked up in the `PATH` and, on Windows, where cwRsync and MSYS2
//! install it), its version or "not found" with where to get it, and the sync pairs with Add, Edit and Remove
//! (the window's pair dialog and question, [`SyncHost`]; the settings open again afterwards).

use super::SettingsDialog;
use super::rows::{Rows, update_settings_typed};
use crate::shared::Shared;
use crate::widgets::controls::{error_color, help_text, small_button};
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::settings::Settings;
use filemar_i18n::t;
use gpui::{
    App, AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use std::rc::Rc;

/// What the window does for the rsync part of the settings.
pub(crate) trait SyncHost {
    /// The pair dialog for the pair `id`, or a new pair.
    fn edit(&self, id: Option<String>, window: &mut Window, cx: &mut App);
    /// Asks, then removes the pair `id`.
    fn remove(&self, id: String, window: &mut Window, cx: &mut App);
}

/// The program field, made when first shown.
pub(crate) type ProgramField = Option<(Entity<TextInput>, Subscription)>;

pub(crate) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    r.section(t("prefs.rsync"));
    let shared = Shared::get(cx);
    let repaint = shared.network().repaint();
    let found = crate::sync::rsync(&s.cloud.rsync.program, &repaint);
    let windows = filemar_platform::current().network().free_drive_letters().is_some();
    let label = t("prefs.rsync_program");
    if r.visible(&[label, t("prefs.rsync_program_help"), "rsync"]) {
        let field = program_field(d, s, window, cx);
        let p = r.p;
        let status = match &found {
            None => help_text(t("prefs.checking"), p),
            Some(f) => match (&f.program, &f.version) {
                (Some(program), Some(version)) => help_text(format!("{version}\n{}", program.display()), p),
                _ => {
                    let get = if windows { t("prefs.rsync_get_windows") } else { t("prefs.rsync_get_linux") };
                    help_text(format!("{}\n{get}", t("cloud.rsync_missing")), p).text_color(error_color(p))
                }
            },
        };
        r.setting_below(label, t("prefs.rsync_program_help"), text_field(&field, p, window, cx));
        r.add(status);
        r.end_row();
    }
    let Some(host) = d.sync_host.clone() else { return };
    let titles: Vec<String> = s.cloud.rsync.pairs.iter().map(|p| p.title()).collect();
    let mut texts: Vec<&str> = titles.iter().map(String::as_str).collect();
    texts.extend([t("prefs.rsync_pairs"), t("cloud.add_pair")]);
    if !r.visible(&texts) {
        return;
    }
    let p = r.p;
    for (i, pair) in s.cloud.rsync.pairs.iter().enumerate() {
        let (edit_host, remove_host) = (host.clone(), host.clone());
        let (edit_id, remove_id) = (pair.id.clone(), pair.id.clone());
        let edit = small_button(("pair-edit", i), t("cloud.edit"), true, p)
            .on_click(move |_, window, cx| edit_host.edit(Some(edit_id.clone()), window, cx));
        let remove = small_button(("pair-remove", i), t("cloud.remove"), true, p)
            .on_click(move |_, window, cx| remove_host.remove(remove_id.clone(), window, cx));
        let sides = format!("{} → {}", pair.local, pair.remote);
        r.setting(&pair.title(), &sides, div().flex().gap(px(8.0)).child(edit).child(remove));
    }
    if s.cloud.rsync.pairs.is_empty() {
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
    if let Some((field, _)) = &d.rsync_program {
        return field.clone();
    }
    let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t("prefs.rsync_program_placeholder")));
    field.update(cx, |f, cx| f.set_text(s.cloud.rsync.program.clone(), cx));
    let sub = cx.subscribe(&field, |d, field, e: &InputEvent, cx| match e {
        InputEvent::Changed => {
            let text = field.read(cx).text().trim().to_owned();
            update_settings_typed(d, cx, |s| s.cloud.rsync.program = text);
        }
        InputEvent::Cancel => cx.emit(super::SettingsEvent::Close),
        _ => {}
    });
    d.rsync_program = Some((field.clone(), sub));
    field
}
