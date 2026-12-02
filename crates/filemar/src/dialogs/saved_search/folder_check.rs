//! Whether the saved search's folder exists, looked up on a worker for the text typed last.

/// What the worker found at the typed folder.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FolderState {
    Checking,
    Exists,
    Missing,
}

/// The folder text last looked up and what was found there.
pub(super) struct FolderCheck {
    text: String,
    state: FolderState,
}

impl FolderCheck {
    /// Nothing looked up yet.
    pub(super) fn new() -> Self {
        FolderCheck { text: String::new(), state: FolderState::Checking }
    }

    /// Starts a lookup of `text`; false when that text was looked up already.
    pub(super) fn begin(&mut self, text: &str) -> bool {
        if text == self.text {
            return false;
        }
        self.text = text.to_owned();
        self.state = FolderState::Checking;
        true
    }

    /// The worker's answer for `text`; false when another text was typed since (the answer is dropped).
    pub(super) fn found(&mut self, text: &str, exists: bool) -> bool {
        if self.text != text {
            return false;
        }
        self.state = if exists { FolderState::Exists } else { FolderState::Missing };
        true
    }

    /// The folder typed last does not exist.
    pub(super) fn missing(&self) -> bool {
        self.state == FolderState::Missing
    }
}
