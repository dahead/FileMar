//! A program filemar starts for the user: a custom command, a folder program ("Open with ▸" for folders) or a shell.
//! [`ProgramCall`] is the shared part – the program, its [`ArgTemplate`] and the [`WorkingDir`] – read once from the
//! settings and written back in its canonical spelling; [`ProgramCall::launches`] fills it for the selected items.
//! Environment variables are expanded the platform's way when the program starts (`%VAR%` on Windows, `$VAR` /
//! `${VAR}` and a leading `~` elsewhere).

mod env;
mod template;

pub use template::{Arg, ArgTemplate, Piece, Placeholder};

use crate::copy_path::PathStyle;
use env::Tilde;
use filemar_fs::path::{Item, LocalPath};
use std::fmt;

/// The program to start as typed, trimmed and never empty: a full path, a program on the `PATH`, or (for a custom
/// command) a document or URL to open. Which of these it is, the system decides when it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program(String);

impl Program {
    /// The program written `text`; `None` when nothing is written.
    pub fn new(text: &str) -> Option<Program> {
        let text = text.trim();
        (!text.is_empty()).then(|| Program(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The program with its environment variables expanded.
    pub fn expand(&self, style: PathStyle, env: &dyn Fn(&str) -> Option<String>) -> String {
        env::expand(&self.0, Tilde::Home, style, env)
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Serde form of an optional program: its text, `""` for none.
pub mod program_text {
    use super::Program;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(program: &Option<Program>, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(program.as_ref().map_or("", Program::as_str))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Program>, D::Error> {
        Ok(Program::new(&String::deserialize(deserializer)?))
    }
}

/// The folder a program starts in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum WorkingDir {
    /// The current folder.
    #[default]
    Folder,
    /// A folder written with placeholders and environment variables (one argument, never split).
    At(Arg),
}

impl WorkingDir {
    /// The working folder written `text`; nothing written is [`WorkingDir::Folder`].
    pub fn parse(text: &str) -> WorkingDir {
        match text.trim() {
            "" => WorkingDir::Folder,
            text => WorkingDir::At(Arg::parse(text)),
        }
    }
}

/// As typed; empty for [`WorkingDir::Folder`].
impl fmt::Display for WorkingDir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorkingDir::Folder => Ok(()),
            WorkingDir::At(arg) => arg.fmt(f),
        }
    }
}

impl serde::Serialize for WorkingDir {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for WorkingDir {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<WorkingDir, D::Error> {
        <String as serde::Deserialize>::deserialize(d).map(|text| WorkingDir::parse(&text))
    }
}

/// With whose rights a program starts. Other than `Normal` only where the platform can elevate; elsewhere starting
/// fails with `Unsupported`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunAs {
    /// With filemar's rights.
    #[default]
    Normal,
    /// With administrator rights (Windows: the UAC prompt).
    Admin,
    /// As another user the system asks for (Windows "Run as different user"), not with filemar's rights.
    Unelevated,
}

/// How often a program starts for the selected items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Starts {
    /// Once for the whole selection.
    Once,
    /// Once per selected item.
    PerItem,
}

/// A program with its arguments and working folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgramCall {
    /// `None`: not written yet; such a call starts nothing.
    pub program: Option<Program>,
    pub args: ArgTemplate,
    pub working_dir: WorkingDir,
}

/// One program start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: LocalPath,
}

impl ProgramCall {
    /// A call of no program yet with the arguments `args`.
    pub fn with_args(args: ArgTemplate) -> ProgramCall {
        ProgramCall { program: None, args, working_dir: WorkingDir::Folder }
    }

    /// The program starts for `items` in `folder` (nothing selected: the folder itself); none without a program.
    pub fn launches(
        &self,
        items: &[Item],
        folder: &LocalPath,
        starts: Starts,
        style: PathStyle,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Vec<Launch> {
        let Some(program) = &self.program else { return Vec::new() };
        let folder_item = Item::folder(folder.as_path());
        let items = if items.is_empty() { std::slice::from_ref(&folder_item) } else { items };
        let groups: Vec<&[Item]> = match starts {
            Starts::Once => vec![items],
            Starts::PerItem => items.chunks(1).collect(),
        };
        let program = program.expand(style, env);
        groups
            .into_iter()
            .map(|group| {
                let working_dir = match &self.working_dir {
                    WorkingDir::Folder => folder.clone(),
                    WorkingDir::At(dir) => LocalPath::stored(dir.fill(group, &folder_item, style, env)),
                };
                let args = self.args.fill(group, &folder_item, style, env);
                Launch { program: program.clone(), args, working_dir }
            })
            .collect()
    }
}
