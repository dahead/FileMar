//! "Open with ▸" for folders (Settings → Files and folders): the file managers, terminals and editors the user chose.
//! Each starts in the folder; [`Placeholder::Path`] in its arguments stands for the folder (one argument, so spaces
//! need no quotes), environment variables are expanded like in custom commands.

use crate::copy_path::PathStyle;
use crate::custom_commands::{CommandTarget, CustomCommand, Launch, Placeholder};
use filemar_fs::path::{Item, LocalPath};
use serde::{Deserialize, Serialize};

filemar_fs::serial_type!(
    /// A folder program while the app runs (not stored: made when the settings are read).
    pub FolderAppId
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderApp {
    #[serde(skip, default = "FolderAppId::new")]
    pub id: FolderAppId,
    pub name: String,
    /// A full path or a program on the `PATH`.
    pub program: String,
    pub arguments: String,
}

impl Default for FolderApp {
    fn default() -> Self {
        Self {
            id: FolderAppId::new(),
            name: String::new(),
            program: String::new(),
            arguments: Placeholder::Path.token().into(),
        }
    }
}

impl FolderApp {
    /// The program start that opens `folder`; `None` without a program.
    pub fn launch(&self, folder: &LocalPath, style: PathStyle, env: &dyn Fn(&str) -> Option<String>) -> Option<Launch> {
        if self.program.trim().is_empty() {
            return None;
        }
        let command = CustomCommand {
            name: self.name.clone(),
            program: self.program.clone(),
            arguments: self.arguments.clone(),
            target: CommandTarget::Folders,
            ..Default::default()
        };
        command.launches(&[Item::folder(folder.as_path())], folder, style, env).into_iter().next()
    }
}
