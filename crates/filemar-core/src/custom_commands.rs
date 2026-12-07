//! Custom commands (Settings → Custom commands): the user's own programs and scripts for the selection or the
//! current folder, e.g. "Open in VS Code" = `code {paths}`: a [`ProgramCall`] with the items it applies to and where it
//! is offered.

use crate::copy_path::PathStyle;
use crate::program::{ArgTemplate, Launch, Placeholder, Program, ProgramCall, RunAs, Starts, WorkingDir};
use filemar_fs::listing::{ExtList, FileType};
use filemar_fs::path::{Item, LocalPath};
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

/// Which items a command applies to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandTarget {
    #[default]
    FilesAndFolders,
    Files,
    Folders,
}

impl Choice for CommandTarget {
    const ALL: &'static [CommandTarget] =
        &[CommandTarget::FilesAndFolders, CommandTarget::Files, CommandTarget::Folders];

    fn label(self) -> &'static str {
        match self {
            CommandTarget::FilesAndFolders => tr_mark!("prefs.files_folders"),
            CommandTarget::Files => tr_mark!("prefs.files"),
            CommandTarget::Folders => tr_mark!("common.folders"),
        }
    }
}

filemar_fs::serial_type!(
    /// A custom command while the app runs (not stored: made when the settings are read).
    pub CustomCommandId
);

/// A custom command. Stored with the program's fields flat beside the others (see [`StoredCommand`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredCommand", into = "StoredCommand")]
pub struct CustomCommand {
    pub id: CustomCommandId,
    pub name: String,
    /// The program (a full path, a program on the `PATH`, or a document / URL to open), its arguments and the
    /// folder it starts in.
    pub call: ProgramCall,
    pub target: CommandTarget,
    /// Only for these extensions, empty = all. Folders are not affected.
    pub extensions: ExtList,
    pub in_context_menu: bool,
    /// Shown as a button in the command bar.
    pub on_toolbar: bool,
    /// [`RunAs::Normal`] or [`RunAs::Admin`] (stored as the bool `run_as_admin`).
    pub run_as: RunAs,
    /// Start the program once per selected item instead of once for the whole selection.
    pub per_item: bool,
}

impl Default for CustomCommand {
    /// A new command (with a new id) for the selected items.
    fn default() -> Self {
        Self {
            id: CustomCommandId::new(),
            name: String::new(),
            call: ProgramCall::with_args(ArgTemplate::of(Placeholder::Paths)),
            target: CommandTarget::FilesAndFolders,
            extensions: ExtList::default(),
            in_context_menu: true,
            on_toolbar: false,
            run_as: RunAs::Normal,
            per_item: false,
        }
    }
}

/// The commands with a program, in their order: the ones the menus, the command bar and the palette offer (a
/// command is kept while its program is not written yet, so it can be finished in the settings).
pub fn ready(commands: &[CustomCommand]) -> impl Iterator<Item = &CustomCommand> {
    commands.iter().filter(|c| c.call.program.is_some())
}

impl CustomCommand {
    /// Whether the command applies to items of `types` (an empty selection means the current folder, a folder).
    pub fn applies_to(&self, types: &[FileType]) -> bool {
        if self.call.program.is_none() {
            return false;
        }
        if types.is_empty() {
            return self.target != CommandTarget::Files;
        }
        types.iter().all(|ty| match (ty, self.target) {
            (FileType::Folder, CommandTarget::Files) | (FileType::File(_), CommandTarget::Folders) => false,
            (FileType::Folder, CommandTarget::FilesAndFolders | CommandTarget::Folders) => true,
            (FileType::File(ext), CommandTarget::FilesAndFolders | CommandTarget::Files) => {
                self.extensions.is_empty() || ext.as_ref().is_some_and(|ext| self.extensions.contains(ext))
            }
        })
    }

    /// The programs to start for `items` in `folder` (one per item with [`Self::per_item`]).
    pub fn launches(
        &self,
        items: &[Item],
        folder: &LocalPath,
        style: PathStyle,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Vec<Launch> {
        let starts = if self.per_item { Starts::PerItem } else { Starts::Once };
        self.call.launches(items, folder, starts, style, env)
    }
}

/// A custom command as `settings.toml` keeps it: the program's fields flat, ids not stored.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StoredCommand {
    name: String,
    #[serde(with = "crate::program::program_text")]
    program: Option<Program>,
    arguments: ArgTemplate,
    working_dir: WorkingDir,
    target: CommandTarget,
    extensions: ExtList,
    in_context_menu: bool,
    on_toolbar: bool,
    run_as_admin: bool,
    per_item: bool,
}

impl Default for StoredCommand {
    fn default() -> Self {
        CustomCommand::default().into()
    }
}

impl From<StoredCommand> for CustomCommand {
    fn from(s: StoredCommand) -> Self {
        CustomCommand {
            id: CustomCommandId::new(),
            name: s.name,
            call: ProgramCall { program: s.program, args: s.arguments, working_dir: s.working_dir },
            target: s.target,
            extensions: s.extensions,
            in_context_menu: s.in_context_menu,
            on_toolbar: s.on_toolbar,
            run_as: if s.run_as_admin { RunAs::Admin } else { RunAs::Normal },
            per_item: s.per_item,
        }
    }
}

impl From<CustomCommand> for StoredCommand {
    fn from(c: CustomCommand) -> Self {
        StoredCommand {
            name: c.name,
            program: c.call.program,
            arguments: c.call.args,
            working_dir: c.call.working_dir,
            target: c.target,
            extensions: c.extensions,
            in_context_menu: c.in_context_menu,
            on_toolbar: c.on_toolbar,
            run_as_admin: c.run_as == RunAs::Admin,
            per_item: c.per_item,
        }
    }
}
