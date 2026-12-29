//! A copy of filemar on this computer ([`ProgramCopy`]): several can lie in different folders, and the one the
//! system starts at login or for a folder may be older than the one the user starts. A copy that hands its command
//! line to the running one says which it is, so an older running copy can make way for it.

use crate::update::Version;
use std::fmt;
use std::path::{Path, PathBuf};

/// A copy of filemar: its program file and its version. Written `<version>,<program file>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramCopy {
    program: PathBuf,
    version: Version,
}

impl ProgramCopy {
    /// The copy of this build, which lies at `program`.
    pub fn of_this_build(program: PathBuf) -> ProgramCopy {
        ProgramCopy { program, version: Version::current() }
    }

    /// The copy written `text`; `None` when that names no version or no program file.
    pub fn parse(text: &str) -> Option<ProgramCopy> {
        let (version, program) = text.split_once(',')?;
        let version = Version::parse(version)?;
        (!program.is_empty()).then(|| ProgramCopy { program: PathBuf::from(program), version })
    }

    /// The program file to start.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Whether a running copy of the version `running` makes way for this one: it is a release, and newer. A
    /// development build never takes the place of the copy the user works with.
    pub fn supersedes(&self, running: Version) -> bool {
        self.version.is_release() && self.version > running
    }
}

impl fmt::Display for ProgramCopy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", self.version, self.program.display())
    }
}
