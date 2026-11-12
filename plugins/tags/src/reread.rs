//! Which folders the worker reads again, and when not. The jobs of one round collect their folders ([`Reread`]):
//! each is read once at the end of the round, however many jobs changed tags in it – the whole folder, or only the
//! items the folder watcher named. A folder whose items the round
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
    /// Read whole.
    pub folders: Vec<String>,
    /// Folders of which only these items are read (none of them is in `folders`).
    pub names: Vec<(String, Vec<String>)>,
    /// Folders whose items the round wrote.
    pub written: Vec<String>,
}

impl Reread {
    pub fn folder(&mut self, folder: String) {
        self.names.retain(|(f, _)| *f != folder);
        if !self.folders.contains(&folder) {
            self.folders.push(folder);
        }
    }

    /// The items `names` of `folder` changed (none: the whole folder).
    pub fn items(&mut self, folder: String, names: Vec<String>) {
        if names.is_empty() {
            return self.folder(folder);
        }
        if self.folders.contains(&folder) {
            return;
        }
        match self.names.iter_mut().find(|(f, _)| *f == folder) {
            Some((_, known)) => {
                for name in names {
                    if !known.contains(&name) {
                        known.push(name);
                    }
                }
            }
            None => self.names.push((folder, names)),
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
    fn named_items_are_read_alone_unless_their_folder_is_read_whole() {
        let mut reread = Reread::default();
        reread.items("/a".into(), vec!["x".into()]);
        reread.items("/a".into(), vec!["y".into(), "x".into()]);
        reread.items("/b".into(), vec!["z".into()]);
        assert_eq!(
            reread.names,
            [("/a".to_owned(), vec!["x".to_owned(), "y".into()]), ("/b".into(), vec!["z".into()])]
        );
        // The whole folder covers its named items, before or after them.
        reread.folder("/a".into());
        reread.items("/a".into(), vec!["w".into()]);
        reread.items("/c".into(), Vec::new());
        assert_eq!(reread.folders, ["/a", "/c"]);
        assert_eq!(reread.names, [("/b".to_owned(), vec!["z".to_owned()])]);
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
