//! What the adapters for Unix systems share: shells in a pseudo terminal, local sockets, the temporary folder's
//! system part, copying with permissions and attributes, file details, child processes, downloads, the SSH agent,
//! programs with administrator rights and videos through `ffmpeg`. Where the systems differ, the adapter brings its part in as a type of its own
//! (`SocketRules`, `ContentCopy`, `Accounts`, `FfmpegHost`, `PtyPair`, `AdminPrompt`), so nothing here asks for the system.

pub(crate) mod bounded_child;
pub(crate) mod details;
pub(crate) mod download;
pub(crate) mod elevation;
pub(crate) mod ffmpeg;
pub(crate) mod files;
pub(crate) mod local_socket;
pub(crate) mod pty;
pub(crate) mod spawn;
pub(crate) mod ssh_agent;
pub(crate) mod temp_folder;
