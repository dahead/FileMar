//! "Compare files" (Tools menu, context menu, palette): two or more selected files are compared at once (three or
//! more with each other, finding duplicate groups); selected folders are searched with everything below them
//! together with the selected files, and the shown folder while nothing is selected; one selected file is compared
//! with the one file selected in the other half of a split view, else with a file the system's file dialog asks for. Every comparison is a job of
//! the operations (card, jobs view, queue per drive); "Details…" shows its result as a tab (`::Compare:<id>`) of
//! this window, an open one brought to the front.

use super::Root;
use super::compare::CompareSession;
use super::part::{WinCx, WindowRequest};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::list::{CompareSelection, HardLinkPlan};
use crate::ops::{self, JobSpec};
use filemar_core::session::WindowId;
use filemar_fs::listing::Hidden;
use filemar_fs::transfer::JobId;
use filemar_fs::transfer::{ConflictPolicy, Resolution};
use filemar_i18n::t;
use filemar_ui_base::notice::{Notice, Severity};
use gpui::{App, PathPromptOptions, Window};
use std::path::PathBuf;

/// "Details…" of comparison `id`: its result as a tab of `window`.
pub(crate) fn show_compare_result(id: JobId, window: &mut Window, cx: &mut App) {
    if let Some(root) = window.root::<Root>().flatten() {
        root.update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.show_compare_result(id, wcx)));
    }
}

impl CompareSession {
    /// Starts comparing the selection of the active list (see the module).
    pub(super) fn compare_files(&mut self, wcx: &mut WinCx<'_, '_>) {
        let Some(list) = wcx.read.active_list() else { return };
        let id = wcx.read.id().to_owned();
        let list = list.read(wcx.cx);
        if !list.can_compare_files() {
            return;
        }
        let CompareSelection { files, folders } = list.compare_selection();
        if files.len() > 1 || !folders.is_empty() {
            return start_compare(files, folders, &id, wcx.cx);
        }
        let Some(first) = files.into_iter().next() else { return };
        if let Some(second) = other_half_file(wcx.read.tabs(), wcx.cx) {
            return start_compare(vec![first, second], Vec::new(), &id, wcx.cx);
        }
        let prompt = Some(t("compare.compare_button").into());
        let chosen =
            wcx.cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt });
        wcx.cx
            .spawn_in(wcx.window, async move |root, cx| {
                let Ok(Ok(Some(paths))) = chosen.await else { return };
                let Some(second) = paths.into_iter().next() else { return };
                let _ = root.update(cx, |_, cx| start_compare(vec![first, second], Vec::new(), &id, cx));
            })
            .detach();
    }

    /// "Replace with hard links" in a compare view: the selected duplicates become names of the files kept from
    /// their groups, as a job (undo restores them from the trash). Selected files whose whole group is selected
    /// are left as they are, and the status bar says so.
    pub(super) fn replace_with_hard_links(&mut self, wcx: &mut WinCx<'_, '_>) {
        let Some(list) = wcx.read.active_list() else { return };
        let HardLinkPlan { pairs, alone } = list.read(wcx.cx).hard_link_plan();
        if alone > 0 {
            let text = filemar_i18n::tn!("compare.n_whole_group_selected", alone);
            // Nothing at all to replace is an error; some files left out is worth knowing.
            let severity = if pairs.is_empty() { Severity::Error } else { Severity::Info };
            wcx.request(WindowRequest::Message(Notice::new(severity, text)));
        }
        if !pairs.is_empty() {
            let id = wcx.read.id();
            ops::start_job(JobSpec::HardLinks { pairs }, ConflictPolicy::Fixed(Resolution::Skip), id, wcx.cx);
        }
    }
}

/// The one file selected in the other half of the split view, if it can be compared.
fn other_half_file(tabs: &crate::tabs::Tabs, cx: &App) -> Option<PathBuf> {
    let other = tabs.other_half()?;
    let list = tabs.strip().tabs()[other].content().pane()?.read(cx).shown(cx);
    let targets = list.can_compare_files().then(|| list.targets())?;
    match &targets.items[..] {
        [one] if !one.is_folder() => Some(one.path.clone()),
        _ => None,
    }
}

/// Starts the comparison job for window `id`.
fn start_compare(files: Vec<PathBuf>, folders: Vec<PathBuf>, id: &WindowId, cx: &mut App) {
    // Only items on this computer are compared (the lists that offer it show them; a chosen file is one).
    let local = |paths: Vec<PathBuf>| paths.iter().filter_map(|p| crate::archive::local_path(p)).collect();
    let (files, folders) = (local(files), local(folders));
    // Hidden files below the folders as the lists show them.
    let hidden = Hidden::from_show_hidden(SettingsStore::read(cx).list.show_hidden);
    let spec = JobSpec::Compare { files, folders, hidden, result: Default::default() };
    // A comparison has no conflicts to decide.
    ops::start_job(spec, ConflictPolicy::Fixed(Resolution::Skip), id, cx);
}
