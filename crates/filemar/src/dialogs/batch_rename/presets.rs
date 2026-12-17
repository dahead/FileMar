//! The batch rename dialog's presets: the menu at the top (built-in presets, the user's own, Save as, Delete,
//! Import, Export, Open folder, and whether built-in ones are shown), the row that asks for a name while saving, and
//! the line that reports what the last preset action did. The user's presets are read from their folder each time
//! the dialog opens and after every change; all file work runs on workers.

use super::dialog::{BatchRename, RenameOutcome};
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::dropdown::DropdownSlot;
use crate::widgets::modal;
use crate::widgets::{InputEvent, TextInput};
use filemar_core::rename_presets::{
    self, BuiltInPreset, PresetFolder, PresetKind, PresetName, PresetNameProblem, RenamePreset, SavedPresets,
};
use filemar_core::store::ConfigDir;
use filemar_i18n::{t, tf, tn};
use filemar_ui_base::notice::Notice;
use gpui::{App, AppContext as _, Context, ElementId, Entity, PathPromptOptions, Subscription, Window};
use gpui_popup_menu::{MenuEntry, MenuItem};
use std::path::PathBuf;

/// The dialog's one drop-down: the preset menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PresetMenu;

impl From<PresetMenu> for ElementId {
    fn from(_: PresetMenu) -> ElementId {
        ElementId::Name("rename-presets".into())
    }
}

/// The row that asks for a name while the recipe is saved as a preset.
pub(super) struct SaveAs {
    pub(super) input: Entity<TextInput>,
    /// The typed name, or why it cannot be one.
    pub(super) name: Result<PresetName, PresetNameProblem>,
    _sub: Subscription,
}

/// What the dialog knows about presets.
pub(super) struct Presets {
    folder: PresetFolder,
    saved: SavedPresets,
    /// The preset loaded or saved last: the menu names it and offers to delete it when it is the user's.
    pub(super) current: Option<PresetKind>,
    pub(super) save_as: Option<SaveAs>,
    /// What the last preset action did.
    pub(super) notice: Option<Notice>,
    pub(super) menu: DropdownSlot<PresetMenu>,
}

impl Presets {
    pub(super) fn new() -> Presets {
        Presets {
            folder: PresetFolder::of(&ConfigDir::current()),
            saved: SavedPresets::default(),
            current: None,
            save_as: None,
            notice: None,
            menu: DropdownSlot::default(),
        }
    }

    pub(super) fn folder(&self) -> &PresetFolder {
        &self.folder
    }

    /// Is `name` one of the user's presets (letter case as the platform's file names)?
    pub(super) fn exists(&self, name: &PresetName) -> bool {
        let case = filemar_platform::current().path_case();
        let key = case.key(name.as_str());
        self.saved.presets.iter().any(|p| matches!(&p.kind, PresetKind::Saved(n) if case.key(n.as_str()) == key))
    }
}

fn rules() -> filemar_fs::path::NameRules {
    filemar_platform::current().name_rules()
}

impl BatchRename {
    /// Reads the user's presets again (on a worker), then shows `notice`, or names the files that are no preset.
    pub(super) fn reload_presets(&mut self, notice: Option<Notice>, cx: &mut Context<Self>) {
        let folder = self.presets().folder().clone();
        filemar_ui_base::worker::run(
            cx,
            "rename-presets",
            move || folder.read(rules()),
            move |this, saved, cx| {
                let presets = this.presets_mut();
                presets.saved = saved.unwrap_or_default();
                if notice.is_some() {
                    presets.notice = notice;
                } else if !presets.saved.unreadable.is_empty() {
                    let names: Vec<String> = presets
                        .saved
                        .unreadable
                        .iter()
                        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .collect();
                    presets.notice = Some(Notice::error(tf!("rename.presets_unreadable", names.join(", "))));
                }
                cx.notify();
            },
        );
    }

    /// What the preset menu shows, taken while rendering: the menu is built in the click handler, while the dialog
    /// is borrowed and cannot be read.
    pub(super) fn preset_menu_facts(&self, cx: &App) -> PresetMenuFacts {
        let presets = self.presets();
        PresetMenuFacts {
            saved: presets.saved.presets.clone(),
            current: presets.current.clone(),
            show_builtin: SettingsStore::read(cx).tools.show_builtin_rename_presets,
        }
    }

    /// Takes the recipe of `preset`.
    fn load_preset(&mut self, preset: RenamePreset, window: &mut Window, cx: &mut Context<Self>) {
        self.set_recipe(preset.recipe, window, cx);
        let presets = self.presets_mut();
        presets.current = Some(preset.kind);
        presets.notice = None;
        presets.save_as = None;
        cx.notify();
    }

    /// Shows the row that asks for the preset's name (the current preset's name, when it is the user's).
    fn start_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = match &self.presets().current {
            Some(PresetKind::Saved(name)) => name.to_string(),
            _ => String::new(),
        };
        let input =
            cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(t("rename.preset_name")));
        input.update(cx, |i, cx| {
            i.set_text(text.clone(), cx);
            i.select_all(cx);
        });
        let sub = cx.subscribe(&input, |this, input, e: &InputEvent, cx| match e {
            InputEvent::Changed => {
                let name = PresetName::new(input.read(cx).text(), rules());
                if let Some(save) = &mut this.presets_mut().save_as {
                    save.name = name;
                }
                cx.notify();
            }
            InputEvent::Submit => this.save_preset(cx),
            InputEvent::Cancel => this.cancel_save(cx),
            _ => {}
        });
        TextInput::focus(&input, window, cx);
        let presets = self.presets_mut();
        presets.save_as = Some(SaveAs { input, name: PresetName::new(&text, rules()), _sub: sub });
        presets.notice = None;
        cx.notify();
    }

    pub(super) fn cancel_save(&mut self, cx: &mut Context<Self>) {
        self.presets_mut().save_as = None;
        cx.notify();
    }

    /// Saves the recipe under the typed name (replacing a preset of that name: the button said so).
    pub(super) fn save_preset(&mut self, cx: &mut Context<Self>) {
        let Some(Ok(name)) = self.presets().save_as.as_ref().map(|s| s.name.clone()) else { return };
        let (folder, recipe) = (self.presets().folder().clone(), self.plan().recipe().clone());
        let work_name = name.clone();
        filemar_ui_base::worker::run(
            cx,
            "rename-preset-save",
            move || folder.save(&work_name, &recipe),
            move |this, result, cx| {
                let notice = match result {
                    Some(Ok(())) => {
                        let presets = this.presets_mut();
                        presets.save_as = None;
                        let text = tf!("rename.preset_saved", name);
                        presets.current = Some(PresetKind::Saved(name));
                        Notice::info(text)
                    }
                    Some(Err(e)) => Notice::error(tf!("rename.preset_not_saved", e)),
                    None => return,
                };
                this.reload_presets(Some(notice), cx);
            },
        );
    }

    /// Deletes the current preset when it is the user's.
    fn delete_preset(&mut self, cx: &mut Context<Self>) {
        let Some(PresetKind::Saved(name)) = self.presets().current.clone() else { return };
        let folder = self.presets().folder().clone();
        let work_name = name.clone();
        filemar_ui_base::worker::run(
            cx,
            "rename-preset-delete",
            move || folder.delete(&work_name),
            move |this, result, cx| {
                let notice = match result {
                    Some(Ok(())) => {
                        this.presets_mut().current = None;
                        Notice::info(tf!("rename.preset_deleted", name))
                    }
                    Some(Err(e)) => Notice::error(tf!("rename.preset_not_deleted", name, e)),
                    None => return,
                };
                this.reload_presets(Some(notice), cx);
            },
        );
    }

    /// Asks for preset files and copies the valid ones into the folder.
    fn import_presets(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t("rename.preset_import").into()),
        };
        let chosen = cx.prompt_for_paths(options);
        let folder = self.presets().folder().clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let _ = this.update(cx, move |_, cx| {
                filemar_ui_base::worker::run(
                    cx,
                    "rename-preset-import",
                    move || paths.iter().map(|p| (p.clone(), folder.import(p, rules()))).collect::<Vec<_>>(),
                    |this, results, cx| {
                        let Some(results) = results else { return };
                        this.reload_presets(Some(import_notice(results)), cx);
                    },
                );
            });
        })
        .detach();
    }

    /// Asks where to write the recipe as a preset file.
    fn export_preset(&mut self, cx: &mut Context<Self>) {
        let suggested = match &self.presets().current {
            Some(kind) => format!("{}.toml", kind.label()),
            None => "rename-preset.toml".to_owned(),
        };
        let home = std::env::home_dir().unwrap_or_default();
        let chosen = cx.prompt_for_new_path(&home, Some(&suggested));
        let recipe = self.plan().recipe().clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            let _ = this.update(cx, move |_, cx| {
                let shown = path.display().to_string();
                filemar_ui_base::worker::run(
                    cx,
                    "rename-preset-export",
                    move || rename_presets::export(&recipe, &path),
                    move |this, result, cx| {
                        this.presets_mut().notice = match result {
                            Some(Ok(())) => Some(Notice::info(tf!("rename.preset_exported", shown))),
                            Some(Err(e)) => Some(Notice::error(tf!("rename.preset_not_exported", e))),
                            None => return,
                        };
                        cx.notify();
                    },
                );
            });
        })
        .detach();
    }

    /// Closes the dialog and shows the preset folder in the list.
    fn show_preset_folder(&mut self, cx: &mut Context<Self>) {
        let folder: PathBuf = self.presets().folder().path().to_owned();
        cx.emit(RenameOutcome::ShowPresets { folder, layout: self.layout() });
    }
}

/// What the preset menu shows: the user's presets, the one loaded last and whether built-in ones are shown.
pub(super) struct PresetMenuFacts {
    saved: Vec<RenamePreset>,
    current: Option<PresetKind>,
    show_builtin: bool,
}

impl PresetMenuFacts {
    /// The entries of the preset menu; picking one updates the dialog `entity`.
    pub(super) fn entries(&self, entity: &Entity<BatchRename>) -> Vec<MenuEntry> {
        let show_builtin = self.show_builtin;
        let load = |preset: RenamePreset| {
            let entity = entity.clone();
            let current = self.current.as_ref() == Some(&preset.kind);
            MenuItem::new(preset.kind.label(), move |window, cx| {
                let preset = preset.clone();
                entity.update(cx, |d, cx| d.load_preset(preset, window, cx));
            })
            .checked(current)
        };
        let mut entries = Vec::new();
        if show_builtin {
            entries.push(MenuEntry::Header { label: t("rename.presets_builtin").into(), chip: None });
            entries.extend(
                BuiltInPreset::ALL.iter().map(|&b| {
                    load(RenamePreset { kind: PresetKind::BuiltIn(b), recipe: b.recipe() }).indented().into()
                }),
            );
        }
        entries.push(MenuEntry::Header { label: t("rename.presets_own").into(), chip: None });
        if self.saved.is_empty() {
            entries.push(MenuItem::note(t("rename.presets_none")).indented().into());
        }
        entries.extend(self.saved.iter().cloned().map(|p| load(p).indented().into()));
        entries.push(MenuEntry::Separator);
        let act = |label: String, f: fn(&mut BatchRename, &mut Window, &mut Context<BatchRename>)| {
            let entity = entity.clone();
            MenuItem::new(label, move |window, cx| entity.update(cx, |d, cx| f(d, window, cx))).into()
        };
        entries.push(act(t("rename.preset_save_as").into(), |d, window, cx| d.start_save(window, cx)));
        if let Some(PresetKind::Saved(name)) = &self.current {
            entries.push(act(tf!("rename.preset_delete", name), |d, _, cx| d.delete_preset(cx)));
        }
        entries.push(act(t("rename.preset_import").into(), |d, _, cx| d.import_presets(cx)));
        entries.push(act(t("rename.preset_export").into(), |d, _, cx| d.export_preset(cx)));
        entries.push(act(t("rename.preset_open_folder").into(), |d, _, cx| d.show_preset_folder(cx)));
        entries.push(MenuEntry::Separator);
        entries.push(
            MenuItem::new(t("prefs.show_builtin_rename_presets"), move |_, cx| {
                SettingsStore::update(cx, |s| s.tools.show_builtin_rename_presets = !show_builtin);
            })
            .checked(show_builtin)
            .into(),
        );
        entries
    }
}

/// What an import did: how many presets came in under which names, and which files were refused.
fn import_notice(results: Vec<(PathBuf, Result<PresetName, rename_presets::ImportError>)>) -> Notice {
    let (mut done, mut refused) = (Vec::new(), Vec::new());
    for (path, result) in results {
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match result {
            Ok(name) => done.push(name.to_string()),
            Err(e) => refused.push(format!("{file} ({e})")),
        }
    }
    let mut text = tn!("rename.presets_imported", done.len());
    if refused.is_empty() {
        return Notice::info(text);
    }
    text.push_str("  ");
    text.push_str(&tf!("rename.presets_refused", refused.join(", ")));
    Notice::error(text)
}
