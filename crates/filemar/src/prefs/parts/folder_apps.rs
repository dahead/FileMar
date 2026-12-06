//! The state of "Open with for folders": the programs found on this computer and the editor of the programs in the
//! settings.

use super::list_editor::ListEditor;
use filemar_core::folder_apps::FolderApp;
use filemar_platform::FolderProgram;

#[derive(Default)]
pub(crate) struct FolderAppsPage {
    /// The programs found on this computer (`None` until the worker answered).
    found: Option<Vec<FolderProgram>>,
    looking: bool,
    editor: ListEditor<FolderApp>,
}

impl FolderAppsPage {
    /// The editor of the programs in the settings.
    pub(crate) fn editor(&self) -> &ListEditor<FolderApp> {
        &self.editor
    }

    pub(crate) fn editor_mut(&mut self) -> &mut ListEditor<FolderApp> {
        &mut self.editor
    }

    /// True when the programs should be looked up now (not found, no lookup running); the lookup counts as started.
    pub(crate) fn begin_lookup(&mut self) -> bool {
        let begin = self.found.is_none() && !self.looking;
        if begin {
            self.looking = true;
        }
        begin
    }

    /// The worker's answer.
    pub(crate) fn found(&mut self, programs: Vec<FolderProgram>) {
        self.found = Some(programs);
        self.looking = false;
    }

    pub(crate) fn looking(&self) -> bool {
        self.looking
    }

    /// The programs found (empty until the worker answered).
    pub(crate) fn programs(&self) -> &[FolderProgram] {
        self.found.as_deref().unwrap_or_default()
    }
}
