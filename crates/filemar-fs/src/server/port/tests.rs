//! Replacing on a server without a one-step replace, against a server in memory that can be told to refuse a
//! rename: the old file is gone only once the new one has its name.

use super::{RemoteFs, RemoteMeta, RemoteWriter, replace_by_renames};
use crate::control::Control;
use crate::listing::ItemMeta;
use crate::path::{FileName, ServerPath};
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::sync::Mutex;

/// Files by path, and the rename (from, to) the server refuses.
#[derive(Default)]
struct Memory {
    files: Mutex<BTreeMap<String, &'static str>>,
    refuse: Option<(&'static str, &'static str)>,
}

impl Memory {
    fn with(files: &[(&str, &'static str)]) -> Memory {
        let files = files.iter().map(|(path, text)| (path.to_string(), *text)).collect();
        Memory { files: Mutex::new(files), refuse: None }
    }

    fn files(&self) -> Vec<(String, &'static str)> {
        self.files.lock().unwrap().iter().map(|(path, text)| (path.clone(), *text)).collect()
    }
}

impl RemoteFs for Memory {
    fn home(&self) -> io::Result<ServerPath> {
        Ok(ServerPath::root())
    }

    fn list(&self, _: &ServerPath, _: &mut dyn FnMut(&FileName, ItemMeta), _: &Control) -> io::Result<()> {
        unimplemented!()
    }

    fn stat(&self, _: &ServerPath) -> io::Result<RemoteMeta> {
        unimplemented!()
    }

    fn open_read(&self, _: &ServerPath) -> io::Result<Box<dyn Read + Send>> {
        unimplemented!()
    }

    fn create(&self, _: &ServerPath) -> io::Result<Box<dyn RemoteWriter>> {
        unimplemented!()
    }

    fn make_dir(&self, _: &ServerPath) -> io::Result<()> {
        unimplemented!()
    }

    fn rename(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        let refused = self.refuse.is_some_and(|(f, t)| f == from.as_str() && (t == "*" || t == to.as_str()));
        let mut files = self.files.lock().unwrap();
        if refused || files.contains_key(to.as_str()) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let text = files.remove(from.as_str()).ok_or(io::ErrorKind::NotFound)?;
        files.insert(to.as_str().to_owned(), text);
        Ok(())
    }

    fn remove_file(&self, path: &ServerPath) -> io::Result<()> {
        self.files.lock().unwrap().remove(path.as_str()).map(drop).ok_or(io::ErrorKind::NotFound.into())
    }

    fn remove_dir(&self, _: &ServerPath) -> io::Result<()> {
        unimplemented!()
    }
}

fn path(text: &str) -> ServerPath {
    ServerPath::normalized(text)
}

#[test]
fn the_new_file_takes_the_name_and_nothing_stays_aside() {
    let server = Memory::with(&[("/d/a.txt", "old"), ("/d/new.tmp", "new")]);
    replace_by_renames(&server, &path("/d/new.tmp"), &path("/d/a.txt")).unwrap();
    assert_eq!(server.files(), [("/d/a.txt".to_owned(), "new")]);
}

#[test]
fn a_refused_rename_of_the_new_file_puts_the_old_one_back() {
    let mut server = Memory::with(&[("/d/a.txt", "old"), ("/d/new.tmp", "new")]);
    server.refuse = Some(("/d/new.tmp", "/d/a.txt"));
    assert!(replace_by_renames(&server, &path("/d/new.tmp"), &path("/d/a.txt")).is_err());
    assert_eq!(server.files(), [("/d/a.txt".to_owned(), "old"), ("/d/new.tmp".to_owned(), "new")]);
}

#[test]
fn a_missing_new_file_changes_nothing() {
    let server = Memory::with(&[("/d/a.txt", "old")]);
    assert!(replace_by_renames(&server, &path("/d/missing"), &path("/d/a.txt")).is_err());
    assert_eq!(server.files(), [("/d/a.txt".to_owned(), "old")]);
}

#[test]
fn an_old_file_that_cannot_move_aside_stays() {
    let mut server = Memory::with(&[("/d/a.txt", "old"), ("/d/new.tmp", "new")]);
    server.refuse = Some(("/d/a.txt", "*"));
    assert!(replace_by_renames(&server, &path("/d/new.tmp"), &path("/d/a.txt")).is_err());
    assert_eq!(server.files(), [("/d/a.txt".to_owned(), "old"), ("/d/new.tmp".to_owned(), "new")]);
}
