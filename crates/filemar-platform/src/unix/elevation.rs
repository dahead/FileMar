//! Starting a program with administrator rights (as root). Each system has a tool that asks the user for it
//! ([`AdminPrompt`]); what became of the question shows only when the tool ends, after the start has returned.

use crate::areas::Elevation;
use crate::common::report;
use crate::types::{LaunchRequest, ParentWindow, RunAs, Started};
use crate::{ElevationFailure, PlatformError, PlatformFailure};
use filemar_fs::path::LocalPath;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The execute bits of owner, group and others: a program only root may start is one all the same.
const ANY_EXECUTE: u32 = 0o111;

/// The system's tool that asks the user and then starts a program as root.
pub(crate) trait AdminPrompt: Send + Sync {
    /// The tool's command line for `program`, its outputs set up, for a start in the folder `dir`.
    fn command(&self, program: &AdminProgram, args: &[OsString], dir: &Path) -> io::Result<Command>;
    /// What became of the question, from how the tool ended.
    fn answer(&self, end: &Output) -> Answer;
}

/// How the user or the system answered the question for administrator rights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The program was started.
    Allowed,
    /// The user closed the question.
    Declined,
    Failed(ElevationFailure),
}

/// The full path of a program, so what the user is asked about is what starts: neither a document nor a folder.
pub(crate) struct AdminProgram(PathBuf);

impl AdminProgram {
    /// The program at the path `named`, or called so in the folders `find` looks through.
    fn new(named: &OsStr, find: impl Fn(&str) -> Option<PathBuf>) -> io::Result<AdminProgram> {
        let path = Path::new(named);
        let path = match named.to_str().filter(|name| !name.contains('/')) {
            Some(name) => find(name).ok_or_else(|| PlatformError::NoSuchItem(path.to_path_buf()))?,
            None => std::path::absolute(path)?,
        };
        let Ok(meta) = path.metadata() else { return Err(PlatformError::NoSuchItem(path).into()) };
        if !meta.is_file() || meta.permissions().mode() & ANY_EXECUTE == 0 {
            return Err(PlatformError::NotAProgram.into());
        }
        Ok(AdminProgram(path))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

/// Starts the program of `request` as root through `prompt`; `find` looks up a program named without its folder.
pub(crate) fn launch<P: AdminPrompt>(
    prompt: &'static P,
    request: &LaunchRequest,
    find: impl Fn(&str) -> Option<PathBuf>,
) -> io::Result<Started> {
    if request.run_as != RunAs::Admin {
        return Err(crate::common::unsupported());
    }
    let program = AdminProgram::new(&request.program, find)?;
    let dir = match &request.dir {
        Some(dir) => dir.to_path_buf(),
        None => std::env::current_dir()?,
    };
    start(prompt, program, &request.args, &dir).map(|()| Started::Running)
}

impl<P: AdminPrompt> Elevation for &'static P {
    fn run_as_admin(&self, path: &LocalPath, _parent: Option<ParentWindow>) -> io::Result<()> {
        let program = AdminProgram::new(path.as_os_str(), |_| None)?;
        let dir = path.parent().unwrap_or(Path::new("/"));
        start(*self, program, &[], dir)
    }

    /// A desktop lets no window of root's onto it.
    fn elevates_windows(&self) -> bool {
        false
    }
}

fn start<P: AdminPrompt>(prompt: &'static P, program: AdminProgram, args: &[OsString], dir: &Path) -> io::Result<()> {
    let child = prompt.command(&program, args, dir)?.spawn()?;
    std::thread::Builder::new().name("reap-admin".into()).spawn(move || {
        let Ok(end) = child.wait_with_output() else { return };
        match prompt.answer(&end) {
            Answer::Allowed | Answer::Declined => {}
            Answer::Failed(why) => report(PlatformFailure::NotElevated { program: program.0, why }),
        }
    })?;
    Ok(())
}
