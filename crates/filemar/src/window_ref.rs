//! The address of a window of this or of another filemar process ("Move … to window" menus, the settings' tab
//! groups page, tabs dragged between processes). Two processes may show windows of the same saved session, so a
//! window of another process is named by its process id as well. As text it is `<pid>/<session id>`, or the bare
//! session id for a window of the process that writes it: the form the processes send each other.

use filemar_core::session::WindowId;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", from = "String")]
pub(crate) struct WindowRef {
    /// The process that has the window; `None`: this process.
    pid: Option<u32>,
    id: WindowId,
}

impl WindowRef {
    /// A window of this process.
    pub(crate) fn own(id: WindowId) -> Self {
        Self { pid: None, id }
    }

    /// A window of process `pid` (as its own process names it: `id` without a process id).
    pub(crate) fn peer(pid: u32, id: WindowId) -> Self {
        Self { pid: Some(pid), id }
    }

    /// The process that has the window, if it is another one than this.
    pub(crate) fn pid(&self) -> Option<u32> {
        self.pid.filter(|&p| p != std::process::id())
    }

    /// The window's session id in its own process.
    pub(crate) fn id(&self) -> &WindowId {
        &self.id
    }

    /// The same window named so any process finds it: with this process' id for a window of this process.
    pub(crate) fn with_pid(self) -> Self {
        Self { pid: Some(self.pid.unwrap_or_else(std::process::id)), id: self.id }
    }

    /// The window of this process it names, if it is one.
    pub(crate) fn own_id(&self) -> Option<&WindowId> {
        self.pid().is_none().then_some(&self.id)
    }
}

impl fmt::Display for WindowRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.pid {
            Some(pid) => write!(f, "{pid}/{}", self.id),
            None => write!(f, "{}", self.id),
        }
    }
}

impl From<WindowRef> for String {
    fn from(window: WindowRef) -> String {
        window.to_string()
    }
}

impl From<String> for WindowRef {
    /// Text without a process id (or with one that is no number) names a window of this process.
    fn from(text: String) -> Self {
        match text.split_once('/').and_then(|(pid, id)| Some((pid.parse().ok()?, id))) {
            Some((pid, id)) => Self::peer(pid, WindowId::from(id.to_owned())),
            None => Self::own(WindowId::from(text)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_form_names_the_process() {
        let peer = WindowRef::from("42/abc".to_owned());
        assert_eq!(peer, WindowRef::peer(42, WindowId::from("abc".to_owned())));
        assert_eq!(peer.to_string(), "42/abc");
        let own = WindowRef::from("abc".to_owned());
        assert_eq!(own.own_id().map(WindowId::as_str), Some("abc"));
        assert_eq!(own.to_string(), "abc");
    }

    #[test]
    fn this_process_id_names_an_own_window() {
        let id = WindowId::from("abc".to_owned());
        let named = WindowRef::own(id.clone()).with_pid();
        assert_eq!(named.pid(), None);
        assert_eq!(named.own_id(), Some(&id));
    }
}
