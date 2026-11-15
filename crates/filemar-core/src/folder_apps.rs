//! "Open with ▸" for folders (Settings → Files and folders): the file managers, terminals and editors the user chose.
//! Each starts in the folder; `{path}` in its arguments stands for the folder (one argument, so spaces need no
//! quotes), environment variables are expanded like in custom commands.

use crate::copy_path::PathStyle;
use crate::custom_commands::{CommandTarget, CustomCommand, Launch};
use serde::{Deserialize, Serialize};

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
    pub fn launch(&self, folder: &str, style: PathStyle, env: &dyn Fn(&str) -> Option<String>) -> Option<Launch> {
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
        command.launches(&[(folder, true)], folder, style, env).into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_one_argument_and_the_working_folder() {
        let app = FolderApp { name: "Code".into(), program: "code".into(), arguments: "-n {path}".into() };
        let launch = app.launch("/home/u/my dir", PathStyle::Unix, &|_| None).unwrap();
        assert_eq!(launch.args, ["-n", "/home/u/my dir"]);
        assert_eq!(launch.working_dir, "/home/u/my dir");
    }

    #[test]
    fn an_app_without_a_program_does_not_start() {
        assert_eq!(FolderApp::default().launch("/x", PathStyle::Unix, &|_| None), None);
    }
}
