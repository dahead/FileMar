//! "Compare files" (Tools menu, context menu, palette): two or more selected files are compared at once (three or
//! more with each other, finding duplicate groups); selected folders are searched with everything below them
//! together with the selected files, and the shown folder while nothing is selected; one selected file is compared
//! with the one file selected in the other half of a split view, else with a file the system's file dialog asks for. Every comparison is a job of
//! the operations (card, jobs view, queue per drive); "Details…" shows its result as a tab (`::Compare:<id>`) of
//! this window, an open one brought to the front.

use super::Root;
use crate::ops::{self, JobSpec};
use filemar_fs::transfer::{ConflictPolicy, Resolution};
use filemar_i18n::t;
use gpui::{App, Context, PathPromptOptions, Window};
use std::path::PathBuf;

/// "Details…" of comparison `id`: its result as a tab of `window`.
pub(crate) fn show_compare_result(id: u64, window: &mut Window, cx: &mut App) {
    if let Some(root) = window.root::<Root>().flatten() {
        root.update(cx, |root, cx| root.open_compare_result(id, window, cx));
    }
}

impl Root {
    /// Starts comparing the selection of the active list (see the module).
    pub(super) fn compare_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        if !list.can_compare_files() {
            return;
        }
        let (files, folders) = list.compare_selection();
        if files.len() > 1 || !folders.is_empty() {
            return self.start_compare(files, folders, cx);
        }
        let Some(first) = files.into_iter().next() else { return };
        if let Some(second) = self.other_half_file(cx) {
            return self.start_compare(vec![first, second], Vec::new(), cx);
        }
        let prompt = Some(t("compare.compare_button").into());
        let chosen =
            cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt });
        cx.spawn_in(window, async move |root, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(second) = paths.into_iter().next() else { return };
            let _ = root.update(cx, |root, cx| root.start_compare(vec![first, second], Vec::new(), cx));
        })
        .detach();
    }

    /// The one file selected in the other half of the split view, if it can be compared.
    fn other_half_file(&self, cx: &App) -> Option<PathBuf> {
        let other = self.tabs.other_half()?;
        let list = self.tabs.strip().tabs()[other].content().list()?.read(cx);
        (list.selected_count() == 1 && list.selected_folders() == 0 && list.can_compare_files())
            .then(|| list.selected_paths())
            .and_then(|mut p| p.pop())
    }

    fn start_compare(&mut self, files: Vec<PathBuf>, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        // Hidden files below the folders as the lists show them.
        let hidden = crate::shared::Shared::get(cx).settings().show_hidden;
        let spec = JobSpec::Compare { files, folders, hidden, result: Default::default() };
        // A comparison has no conflicts to decide.
        ops::start_job(spec, ConflictPolicy::Fixed(Resolution::Skip), &self.id, cx);
    }

    /// "Replace with hard links" in a compare view: the selected duplicates become names of the files kept from
    /// their groups, as a job (undo restores them from the trash). Selected files whose whole group is selected
    /// are left as they are, and the status bar says so.
    pub(super) fn replace_with_hard_links(&mut self, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let (pairs, alone) = list.read(cx).hard_link_pairs();
        if alone > 0 {
            self.show_message(filemar_i18n::tn!("compare.n_whole_group_selected", alone), pairs.is_empty(), cx);
        }
        if !pairs.is_empty() {
            ops::start_job(JobSpec::HardLinks { pairs }, ConflictPolicy::Fixed(Resolution::Skip), &self.id, cx);
        }
    }

    /// Shows the result of comparison `id`: the tab that shows it, else a new one next to the current tab.
    pub(crate) fn open_compare_result(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let path = filemar_fs::path::Place::compare(id).into_path();
        let index = match self.tabs.strip().tabs().iter().position(|t| t.path() == path && !t.terms().shell_tab()) {
            Some(index) => index,
            None => {
                let group = self.tabs.strip().active_tab().group().map(str::to_owned);
                self.tabs.open(path, None, group, true)
            }
        };
        self.activate_tab(index, window, cx);
        cx.notify();
    }
}
