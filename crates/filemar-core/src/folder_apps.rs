//! "Open with ▸" for folders (Settings → Files and folders): the file managers, terminals and editors the user chose.
//! Each starts in the folder; `{path}` in its arguments stands for the folder (one argument, so spaces need no
//! quotes), environment variables are expanded like in custom commands.

use crate::copy_path::PathStyle;
use crate::custom_commands::{CommandTarget, CustomCommand, Launch};
use filemar_fs::path::Item;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderApp {
    pub name: String,
    /// A full path or a program on the `PATH`.
    pub program: String,
    pub arguments: String,
}

impl Default for FolderApp {
    fn default() -> Self {
        Self { name: String::new(), program: String::new(), arguments: "{path}".into() }
    }
}

impl FolderApp {
    /// The program start that opens `folder`; `None` without a program.
    pub fn launch(&self, folder: &Path, style: PathStyle, env: &dyn Fn(&str) -> Option<String>) -> Option<Launch> {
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
        command.launches(&[Item::folder(folder)], folder, style, env).into_iter().next()
    }
}
