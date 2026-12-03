//! The state of "Open with for folders": the programs found on this computer and the text fields of the programs in
//! the settings.

use crate::widgets::TextInput;
use filemar_core::folder_apps::FolderAppId;
use filemar_platform::FolderProgram;
use gpui::{Entity, Subscription};

/// The text fields of every program (made for these programs, in this order) and their subscriptions.
type Fields = (Vec<FolderAppId>, Vec<[Entity<TextInput>; 3]>, Vec<Subscription>);

#[derive(Default)]
pub(crate) struct FolderAppsPage {
    /// The programs found on this computer (`None` until the worker answered).
    found: Option<Vec<FolderProgram>>,
    looking: bool,
    fields: Option<Fields>,
}

impl FolderAppsPage {
    /// Drops the text fields (the settings were replaced or the list changed); they are made again when shown.
    pub(crate) fn forget_fields(&mut self) {
        self.fields = None;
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

    /// Whether the fields are made for the programs `ids`, in this order.
    pub(crate) fn has_fields_for(&self, ids: &[FolderAppId]) -> bool {
        self.fields.as_ref().is_some_and(|(made, ..)| made == ids)
    }

    pub(crate) fn set_fields(
        &mut self,
        ids: Vec<FolderAppId>,
        fields: Vec<[Entity<TextInput>; 3]>,
        subs: Vec<Subscription>,
    ) {
        self.fields = Some((ids, fields, subs));
    }

    /// The fields of each program (name, program, arguments).
    pub(crate) fn fields(&self) -> &[[Entity<TextInput>; 3]] {
        self.fields.as_ref().map_or(&[], |(_, fields, _)| fields.as_slice())
    }
}
