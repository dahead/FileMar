//! Pseudo terminals for the embedded shells: what [`crate::Shells::spawn_shell`] returns. The implementations
//! are the one for Unix systems (their pseudo terminals) and the Windows one (ConPTY).

use std::io::{self, Read, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
}

/// Control of a running shell. Dropping it ends the shell.
pub trait PtyControl: Send {
    fn resize(&self, size: PtySize) -> io::Result<()>;
    /// The shell itself has the terminal: no other program it started is waiting for input there (a Python
    /// prompt, ssh, a password question). Only then may filemar type a command for the shell. May look at the
    /// running processes: call it from a worker. When it cannot be told: `false`.
    fn shell_in_foreground(&self) -> bool;
    /// Ends the shell and everything it started in the terminal.
    fn kill(&self);
}

/// A shell started in a pseudo terminal: its output (`reader` reaches the end once the shell has exited), its
/// input and its control.
pub struct SpawnedPty {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    pub control: Box<dyn PtyControl>,
}
