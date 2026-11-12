//! Which folders the worker reads again, and when not. The jobs of one round collect their folders ([`Reread`]):
//! each is read once at the end of the round, however many jobs changed tags in it. A folder whose items the round
//! wrote is remembered for [`ECHO`] ([`Echoes`]): filemar's folder watcher sees the plugin's own writes and reports
//! the folder as changed right after – that echo is not read a third time.
//!
//! The price: a change by another program within [`ECHO`] after a tag change, reported together with the echo, is
//! read only with the folder's next event.

use std::time::{Duration, Instant};

/// A folder changed this soon after the plugin wrote tags into it is taken for the echo of that write.
pub const ECHO: Duration = Duration::from_secs(1);

/// The folders a round of jobs reads again at its end, each once.
#[derive(Default)]
pub struct Reread {
    pub folders: Vec<String>,
    /// Folders whose items the round wrote.
    pub written: Vec<String>,
}

impl Reread {
    pub fn folder(&mut self, folder: String) {
        if !self.folders.contains(&folder) {
            self.folders.push(folder);
        }
    }

    /// A folder whose items the round wrote: read again at the end, and its echo is expected.
    pub fn wrote(&mut self, folder: String) {
        if !self.written.contains(&folder) {
            self.written.push(folder.clone());
        }
        self.folder(folder);
    }
}

/// The folders written lately, with the time they were read again.
#[derive(Default)]
pub struct Echoes(Vec<(String, Instant)>);

impl Echoes {
    /// `folders` were written and read again at `now`.
    pub fn wrote(&mut self, folders: Vec<String>, now: Instant) {
        self.0.retain(|(f, at)| now < *at + ECHO && !folders.contains(f));
        self.0.extend(folders.into_iter().map(|f| (f, now)));
    }

    /// Whether a change of `folder` reported at `now` is the echo of a write (each write has one echo).
    pub fn is_echo(&mut self, folder: &str, now: Instant) -> bool {
        self.0.retain(|(_, at)| now < *at + ECHO);
        match self.0.iter().position(|(f, _)| f == folder) {
            Some(i) => {
                self.0.swap_remove(i);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_reads_each_folder_once() {
        let mut reread = Reread::default();
        reread.wrote("/a".into());
        reread.folder("/b".into());
        reread.wrote("/a".into());
        reread.folder("/a".into());
        assert_eq!(reread.folders, ["/a", "/b"]);
        assert_eq!(reread.written, ["/a"]);
    }

    #[test]
    fn the_first_change_after_a_write_is_its_echo() {
        let (mut echoes, t0) = (Echoes::default(), Instant::now());
        echoes.wrote(vec!["/a".into(), "/b".into()], t0);
        let soon = t0 + ECHO / 4;
        assert!(echoes.is_echo("/a", soon));
        // The next change is real.
        assert!(!echoes.is_echo("/a", soon));
        assert!(!echoes.is_echo("/c", soon));
        // Too late for an echo.
        assert!(!echoes.is_echo("/b", t0 + ECHO));
        assert!(echoes.0.is_empty());
    }
}
