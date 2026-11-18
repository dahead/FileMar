//! Subfolders of a folder for the breadcrumb's picker and the address completion, read on a thread of their own
//! (never on the UI thread, nor on GPUI's shared background pool) and sorted naturally. The last result is kept,
//! so opening the same picker again shows it at once – and reads the folder again, since nothing tells the picker
//! that a folder changed.

use filemar_core::dir_reader::DirReader;
use filemar_core::listing::sort::natural_cmp;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Subfolders {
    Ready(Arc<Vec<String>>),
    Failed(String),
}

#[derive(Default)]
pub struct Picker {
    last: Option<(PathBuf, bool, Subfolders)>,
    /// The chevron whose picker is open (index of its crumb) and its folder.
    pub open: Option<(usize, PathBuf)>,
}

impl Picker {
    /// The cached subfolders of `folder`, if they were read last.
    pub fn cached(&self, folder: &Path, hidden: bool) -> Option<Subfolders> {
        self.last.as_ref().filter(|(f, h, _)| f == folder && *h == hidden).map(|(_, _, s)| s.clone())
    }

    pub fn store(&mut self, folder: PathBuf, hidden: bool, result: Subfolders) {
        self.last = Some((folder, hidden, result));
    }
}

/// Reads the subfolder names of `folder` on a thread of its own: an unreachable server blocks only that thread,
/// not GPUI's shared background pool.
pub fn read_in_thread(
    folder: PathBuf,
    hidden: bool,
    reader: Arc<dyn DirReader>,
) -> impl Future<Output = Subfolders> + Send + 'static {
    let (tx, rx) = futures::channel::oneshot::channel();
    let spawned = std::thread::Builder::new().name("subfolders".into()).spawn(move || {
        let _ = tx.send(read(&folder, hidden, &*reader));
    });
    let not_started = spawned.err().map(|e| failed(&e));
    async move {
        match not_started {
            Some(result) => result,
            None => rx.await.unwrap_or_else(|e| failed(&e)),
        }
    }
}

/// Reads the subfolder names of `folder` (blocking), names only: no metadata of every entry.
fn read(folder: &Path, hidden: bool, reader: &dyn DirReader) -> Subfolders {
    let mut dirs: Vec<(String, String)> = Vec::new();
    let mut add = |name: &OsStr, is_hidden: bool| {
        if hidden || !is_hidden {
            let name = name.to_string_lossy().into_owned();
            dirs.push((name.to_lowercase(), name));
        }
    };
    let read = match filemar_core::remote::RemotePath::parse(folder) {
        Some(remote) => remote_subfolders(&remote, &mut add),
        None => reader.read_subfolders(folder, &mut add),
    };
    match read {
        Ok(()) => {
            dirs.sort_by(|a, b| natural_cmp(&a.0, &b.0));
            Subfolders::Ready(Arc::new(dirs.into_iter().map(|(_, name)| name).collect()))
        }
        Err(e) => failed(&e),
    }
}

/// The subfolders of a folder on a server (through the shared connection).
fn remote_subfolders(
    remote: &filemar_core::remote::RemotePath,
    add: &mut dyn FnMut(&OsStr, bool),
) -> std::io::Result<()> {
    use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN};
    use filemar_core::remote::RemoteHub as _;
    let fs = filemar_remote::hub().connect(&remote.server)?;
    fs.list(
        &remote.path,
        &mut |name, meta| {
            if meta.attrs & ATTR_DIRECTORY != 0 {
                add(OsStr::new(name), meta.attrs & ATTR_HIDDEN != 0);
            }
        },
        &|| false,
    )
}

fn failed(e: &dyn std::fmt::Display) -> Subfolders {
    Subfolders::Failed(filemar_core::tf!("nav.cannot_read_folder", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_core::listing::ItemMeta;
    use std::ffi::OsStr;
    use std::sync::Mutex;

    /// A reader whose full listing panics: the picker must get by with the subfolder names.
    #[derive(Default)]
    struct NamesOnly {
        thread: Mutex<Option<String>>,
    }

    impl DirReader for NamesOnly {
        fn read_dir(&self, _: &Path, _: &mut dyn FnMut(&OsStr, ItemMeta)) -> std::io::Result<()> {
            panic!("a full listing reads the metadata of every entry");
        }

        fn read_subfolders(&self, _: &Path, visit: &mut dyn FnMut(&OsStr, bool)) -> std::io::Result<()> {
            *self.thread.lock().unwrap() = std::thread::current().name().map(str::to_owned);
            for (name, hidden) in [("b10", false), (".git", true), ("B2", false)] {
                visit(OsStr::new(name), hidden);
            }
            Ok(())
        }
    }

    fn names(result: Subfolders) -> Vec<String> {
        match result {
            Subfolders::Ready(names) => names.to_vec(),
            Subfolders::Failed(e) => panic!("{e}"),
        }
    }

    #[test]
    fn reads_subfolder_names_only_sorted_naturally() {
        let reader = NamesOnly::default();
        assert_eq!(names(read(Path::new("/x"), false, &reader)), ["B2", "b10"]);
        assert_eq!(names(read(Path::new("/x"), true, &reader)), [".git", "B2", "b10"]);
    }

    #[test]
    fn reads_on_a_thread_of_its_own() {
        let reader = Arc::new(NamesOnly::default());
        let result = futures::executor::block_on(read_in_thread(PathBuf::from("/x"), false, reader.clone()));
        assert_eq!(names(result), ["B2", "b10"]);
        assert_eq!(reader.thread.lock().unwrap().as_deref(), Some("subfolders"));
    }
}
