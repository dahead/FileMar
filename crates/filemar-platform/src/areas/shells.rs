use crate::pty;
use filemar_core::place::LocalPath;
use std::io;

/// The embedded terminal's shells ([`crate::Platform::shells`]).
pub trait Shells: Send + Sync {
    /// Installed shells, the default one first. Looks at the disk: call it from a worker.
    fn shells(&self) -> Vec<filemar_core::terminal::shell::ShellInfo>;
    /// Starts `shell` in a pseudo terminal of `size` with the working folder `dir`. Call it from a worker.
    fn spawn_shell(
        &self,
        shell: &filemar_core::terminal::shell::ShellInfo,
        dir: &LocalPath,
        size: pty::PtySize,
    ) -> io::Result<pty::SpawnedPty>;
}
