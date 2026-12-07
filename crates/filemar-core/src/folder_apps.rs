//! "Open with ▸" for folders (Settings → Files and folders): the file managers, terminals and editors the user chose.
//! Each starts in the folder; [`Placeholder::Path`] in its arguments stands for the folder (one argument, so spaces
//! need no quotes), environment variables are expanded like in custom commands.

use crate::copy_path::PathStyle;
use crate::program::{ArgTemplate, Launch, Placeholder, Program, ProgramCall, Starts, WorkingDir};
use filemar_fs::path::LocalPath;
use serde::{Deserialize, Serialize};

filemar_fs::serial_type!(
    /// A folder program while the app runs (not stored: made when the settings are read).
    pub FolderAppId
);

/// A folder program. Stored as its name, program and arguments (see [`StoredFolderApp`]); it always starts in the
/// folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredFolderApp", into = "StoredFolderApp")]
pub struct FolderApp {
    pub id: FolderAppId,
    pub name: String,
    /// A full path or a program on the `PATH`, and its arguments.
    pub call: ProgramCall,
}

impl Default for FolderApp {
    fn default() -> Self {
        Self {
            id: FolderAppId::new(),
            name: String::new(),
            call: ProgramCall::with_args(ArgTemplate::of(Placeholder::Path)),
        }
    }
}

impl FolderApp {
    /// A folder program named `name` that starts `program` with `args`.
    pub fn new(name: String, program: Option<Program>, args: ArgTemplate) -> FolderApp {
        FolderApp { id: FolderAppId::new(), name, call: ProgramCall { program, args, working_dir: WorkingDir::Folder } }
    }

    /// The name in the "Open with ▸" menu: the name given, else the program; `None` without a program (not offered).
    pub fn menu_name(&self) -> Option<&str> {
        let program = self.call.program.as_ref()?;
        Some(match self.name.trim() {
            "" => program.as_str(),
            name => name,
        })
    }

    /// The program start that opens `folder`; `None` without a program.
    pub fn launch(&self, folder: &LocalPath, style: PathStyle, env: &dyn Fn(&str) -> Option<String>) -> Option<Launch> {
        self.call.launches(&[], folder, Starts::Once, style, env).into_iter().next()
    }
}

/// A folder program as `settings.toml` keeps it.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StoredFolderApp {
    name: String,
    #[serde(with = "crate::program::program_text")]
    program: Option<Program>,
    arguments: ArgTemplate,
}

impl Default for StoredFolderApp {
    fn default() -> Self {
        FolderApp::default().into()
    }
}

impl From<StoredFolderApp> for FolderApp {
    fn from(s: StoredFolderApp) -> Self {
        FolderApp::new(s.name, s.program, s.arguments)
    }
}

impl From<FolderApp> for StoredFolderApp {
    fn from(a: FolderApp) -> Self {
        StoredFolderApp { name: a.name, program: a.call.program, arguments: a.call.args }
    }
}
