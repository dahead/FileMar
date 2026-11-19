use super::super::{RemoteFs, RemoteHub, RemoteMeta, RemoteWriter, Server};
use super::*;
use crate::file_ops::FixedDecision;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// A server in memory: path → `None` (folder) or `Some(content)`.
#[derive(Default)]
struct Fake {
    items: Mutex<BTreeMap<String, Option<Vec<u8>>>>,
}

impl Fake {
    fn new(items: &[(&str, Option<&str>)]) -> Arc<Fake> {
        let fake = Fake::default();
        fake.items.lock().unwrap().insert("/".into(), None);
        for (path, content) in items {
            fake.items.lock().unwrap().insert((*path).into(), content.map(|c| c.as_bytes().to_vec()));
        }
        Arc::new(fake)
    }

    fn get(&self, path: &str) -> Option<Option<String>> {
        self.items.lock().unwrap().get(path).map(|c| c.as_ref().map(|c| String::from_utf8_lossy(c).into_owned()))
    }

    fn paths(&self) -> Vec<String> {
        self.items.lock().unwrap().keys().cloned().collect()
    }
}

fn meta_of(content: &Option<Vec<u8>>) -> ItemMeta {
    match content {
        None => ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() },
        Some(c) => ItemMeta { size: c.len() as u64, modified: 1000, ..Default::default() },
    }
}

fn parent_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) => "/",
        Some(i) => &path[..i],
        None => "/",
    }
}

fn not_found() -> io::Error {
    io::ErrorKind::NotFound.into()
}

struct FakeWriter(Arc<Fake>, String, Vec<u8>);

impl Write for FakeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.2.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl RemoteWriter for FakeWriter {
    fn finish(self: Box<Self>) -> io::Result<()> {
        self.0.items.lock().unwrap().insert(self.1.clone(), Some(self.2.clone()));
        Ok(())
    }
}

struct Shared(Arc<Fake>);

impl RemoteFs for Shared {
    fn home(&self) -> io::Result<String> {
        Ok("/".into())
    }
    fn list(&self, dir: &str, visit: &mut dyn FnMut(&str, ItemMeta), _: &dyn Fn() -> bool) -> io::Result<()> {
        let items = self.0.items.lock().unwrap().clone();
        for (path, content) in &items {
            if path != "/" && parent_of(path) == dir {
                visit(path.rsplit('/').next().unwrap(), meta_of(content));
            }
        }
        Ok(())
    }
    fn stat(&self, path: &str) -> io::Result<RemoteMeta> {
        let items = self.0.items.lock().unwrap();
        let content = items.get(path).ok_or_else(not_found)?;
        Ok(RemoteMeta { meta: meta_of(content), ..Default::default() })
    }
    fn open_read(&self, path: &str) -> io::Result<Box<dyn Read + Send>> {
        let content = self.0.items.lock().unwrap().get(path).cloned().flatten().ok_or_else(not_found)?;
        Ok(Box::new(io::Cursor::new(content)))
    }
    fn create(&self, path: &str) -> io::Result<Box<dyn RemoteWriter>> {
        self.0.items.lock().unwrap().insert(path.into(), Some(Vec::new()));
        Ok(Box::new(FakeWriter(self.0.clone(), path.into(), Vec::new())))
    }
    fn make_dir(&self, path: &str) -> io::Result<()> {
        self.0.items.lock().unwrap().insert(path.into(), None);
        Ok(())
    }
    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let mut items = self.0.items.lock().unwrap();
        let moved: Vec<String> =
            items.keys().filter(|k| *k == from || k.starts_with(&format!("{from}/"))).cloned().collect();
        for key in moved {
            let content = items.remove(&key).unwrap();
            items.insert(format!("{to}{}", &key[from.len()..]), content);
        }
        Ok(())
    }
    fn remove_file(&self, path: &str) -> io::Result<()> {
        self.0.items.lock().unwrap().remove(path).map(|_| ()).ok_or_else(not_found)
    }
    fn remove_dir(&self, path: &str) -> io::Result<()> {
        let mut items = self.0.items.lock().unwrap();
        if items.keys().any(|k| k.starts_with(&format!("{path}/"))) {
            return Err(io::Error::other("not empty"));
        }
        items.remove(path).map(|_| ()).ok_or_else(not_found)
    }
}

struct Hub(Arc<Fake>);

impl RemoteHub for Hub {
    fn connect(&self, _: &Server) -> io::Result<Arc<dyn RemoteFs>> {
        Ok(Arc::new(Shared(self.0.clone())))
    }
}

fn op(kind: OpKind, sources: &[&str], target: Option<&str>, fake: &Arc<Fake>, answer: Resolution) -> OpOutcome {
    let request =
        OpRequest { kind, sources: sources.iter().map(PathBuf::from).collect(), target: target.map(PathBuf::from) };
    run(&request, &Hub(fake.clone()), &FixedDecision(answer), &Control::new(), &Progress::default())
}

use std::path::PathBuf;

#[test]
fn a_folder_is_downloaded_and_uploaded() {
    let fake =
        Fake::new(&[("/docs", None), ("/docs/a.txt", Some("aa")), ("/docs/sub", None), ("/docs/sub/b", Some("b"))]);
    let local = tempfile::tempdir().unwrap();
    let to = local.path().to_str().unwrap();
    let out = op(OpKind::Copy, &["sftp://h/docs"], Some(to), &fake, Resolution::Skip);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(std::fs::read_to_string(local.path().join("docs/sub/b")).unwrap(), "b");
    let from = local.path().join("docs");
    let out = op(OpKind::Copy, &[from.to_str().unwrap()], Some("sftp://h/up"), &fake, Resolution::Skip);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(fake.get("/up/docs/a.txt"), Some(Some("aa".into())));
    assert_eq!(out.created, vec![PathBuf::from("sftp://h/up/docs")]);
}

#[test]
fn a_copy_into_its_own_folder_gets_a_new_name() {
    let fake = Fake::new(&[("/a.txt", Some("x"))]);
    let out = op(OpKind::Copy, &["sftp://h/a.txt"], Some("sftp://h/"), &fake, Resolution::Skip);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(fake.get("/a - Copy.txt"), Some(Some("x".into())));
}

#[test]
fn a_move_within_the_server_renames() {
    let fake = Fake::new(&[("/a", None), ("/a/f", Some("1")), ("/b", None)]);
    let out = op(OpKind::Move, &["sftp://h/a"], Some("sftp://h/b"), &fake, Resolution::Skip);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(fake.paths(), ["/", "/b", "/b/a", "/b/a/f"]);
    assert_eq!(out.moved, vec![(PathBuf::from("sftp://h/a"), PathBuf::from("sftp://h/b/a"))]);
}

#[test]
fn nothing_goes_into_itself() {
    let fake = Fake::new(&[("/a", None), ("/a/b", None)]);
    let out = op(OpKind::Copy, &["sftp://h/a"], Some("sftp://h/a/b"), &fake, Resolution::Skip);
    assert_eq!(out.errors.len(), 1);
    assert_eq!(fake.paths(), ["/", "/a", "/a/b"]);
}

#[test]
fn conflicts_skip_replace_or_keep_both() {
    let local = tempfile::tempdir().unwrap();
    let file = local.path().join("f.txt");
    std::fs::write(&file, "new").unwrap();
    let src = file.to_str().unwrap();
    let fake = Fake::new(&[("/f.txt", Some("old"))]);
    op(OpKind::Copy, &[src], Some("sftp://h/"), &fake, Resolution::Skip);
    assert_eq!(fake.get("/f.txt"), Some(Some("old".into())));
    op(OpKind::Copy, &[src], Some("sftp://h/"), &fake, Resolution::KeepBoth);
    assert_eq!(fake.get("/f (2).txt"), Some(Some("new".into())));
    op(OpKind::Copy, &[src], Some("sftp://h/"), &fake, Resolution::Replace);
    assert_eq!(fake.get("/f.txt"), Some(Some("new".into())));
    assert_eq!(fake.paths(), ["/", "/f (2).txt", "/f.txt"]);
}

#[test]
fn a_move_to_this_computer_removes_what_arrived() {
    let fake = Fake::new(&[("/d", None), ("/d/x", Some("1")), ("/d/y", Some("2"))]);
    let local = tempfile::tempdir().unwrap();
    std::fs::create_dir(local.path().join("d")).unwrap();
    std::fs::write(local.path().join("d/y"), "keep").unwrap();
    let out = op(OpKind::Move, &["sftp://h/d"], Some(local.path().to_str().unwrap()), &fake, Resolution::Skip);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    // y was skipped: it stays on the server, and so does its folder.
    assert_eq!(fake.paths(), ["/", "/d", "/d/y"]);
    assert_eq!(std::fs::read_to_string(local.path().join("d/x")).unwrap(), "1");
}

#[test]
fn delete_removes_everything_below() {
    let fake = Fake::new(&[("/d", None), ("/d/e", None), ("/d/e/f", Some("1")), ("/k", Some("2"))]);
    let out = op(OpKind::Delete, &["sftp://h/d"], None, &fake, Resolution::Skip);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(fake.paths(), ["/", "/k"]);
    assert_eq!(out.deleted, vec![PathBuf::from("sftp://h/d")]);
    let out = op(OpKind::Trash, &["sftp://h/k"], None, &fake, Resolution::Skip);
    assert_eq!(out.errors.len(), 1);
}

/// A hostile server's names that would lead out of a download's target are not path parts.
#[test]
fn names_that_leave_their_folder_are_refused() {
    use super::super::is_plain_name;
    for bad in ["", ".", "..", "../../.bashrc", "a/b", "a\\b", "a\0b"] {
        assert!(!is_plain_name(bad), "{bad:?}");
    }
    for good in ["a", ".hidden", "..x", "a b.txt", "ß"] {
        assert!(is_plain_name(good), "{good:?}");
    }
}
