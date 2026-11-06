//! Pseudo terminals for the embedded shells: what [`crate::Platform::spawn_shell`] returns. The implementations
//! are `linux/pty.rs` (Unix 98 PTY) and `windows/pty.rs` (ConPTY).

use std::io::{self, Read, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
}

/// Control of a running shell. Dropping it ends the shell.
pub trait PtyControl: Send {
    fn resize(&self, size: PtySize) -> io::Result<()>;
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
