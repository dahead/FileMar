//! Which filemar runs: its release version and the build number the build script stamped in.

use std::fmt;

/// The commits up to the built one and its short hash, `524 (d78f699)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BuildNumber(&'static str);

impl BuildNumber {
    /// The running program's; `None` when it was built without git.
    const fn running() -> Option<BuildNumber> {
        let stamped = env!("FILEMAR_BUILD");
        if stamped.is_empty() { None } else { Some(BuildNumber(stamped)) }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        self.0
    }
}

/// The version of a filemar program, written `filemar 0.1.25, build 595 (97c2018)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProgramVersion {
    pub(crate) release: &'static str,
    pub(crate) build: Option<BuildNumber>,
}

impl ProgramVersion {
    /// The running program's.
    pub(crate) const RUNNING: ProgramVersion =
        ProgramVersion { release: filemar_core::VERSION, build: BuildNumber::running() };
}

impl fmt::Display for ProgramVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", filemar_core::APP_NAME, self.release)?;
        match self.build {
            Some(build) => write!(f, ", build {}", build.as_str()),
            None => Ok(()),
        }
    }
}
