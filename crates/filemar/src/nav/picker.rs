//! Subfolders of a folder for the breadcrumb's picker and the address completion, read on a thread of their own
//! (never on the UI thread, nor on GPUI's shared background pool) and sorted naturally. The last result is kept,
//! so opening the same picker again shows it at once – and reads the folder again, since nothing tells the picker
//! that a folder changed.

use filemar_fs::listing::DirReader;
use filemar_fs::listing::natural_cmp;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Subfolders {
    Ready(Arc<Vec<String>>),
    Failed(String),
}

#[derive(Default)]
pub(crate) struct Picker {
    last: Option<(PathBuf, bool, Subfolders)>,
    /// The chevron whose picker is open (index of its crumb) and its folder.
    open: Option<(usize, PathBuf)>,
}

impl Picker {
    /// The chevron whose picker is open (index of its crumb) and its folder.
    pub(crate) fn open(&self) -> Option<&(usize, PathBuf)> {
        self.open.as_ref()
    }

    pub(crate) fn set_open(&mut self, open: Option<(usize, PathBuf)>) {
        self.open = open;
    }

    /// The cached subfolders of `folder`, if they were read last.
    pub(crate) fn cached(&self, folder: &Path, hidden: bool) -> Option<Subfolders> {
        self.last.as_ref().filter(|(f, h, _)| f == folder && *h == hidden).map(|(_, _, s)| s.clone())
    }

    pub(crate) fn store(&mut self, folder: PathBuf, hidden: bool, result: Subfolders) {
        self.last = Some((folder, hidden, result));
    }
}

/// Reads the subfolder names of `folder` on a thread of its own: an unreachable server blocks only that thread,
/// not GPUI's shared background pool.
pub(crate) fn read_in_thread(
    folder: PathBuf,
    hidden: bool,
    reader: Arc<dyn DirReader>,
) -> impl Future<Output = Subfolders> + Send + 'static {
    let (tx, rx) = futures::channel::oneshot::channel();
    let spawned = filemar_ui_base::worker::start("subfolders", move || {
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
    let read = match crate::archive::kind_of(folder).remote_path() {
        Some(remote) => remote_subfolders(remote, &mut add),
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
    remote: &filemar_fs::server::RemotePath,
    add: &mut dyn FnMut(&OsStr, bool),
) -> std::io::Result<()> {
    use filemar_fs::listing::{ATTR_DIRECTORY, ATTR_HIDDEN};
    use filemar_fs::server::RemoteHub as _;
    let fs = filemar_remote::hub().connect(&remote.server)?;
    fs.list(
        &remote.path,
        &mut |name, meta| {
            if meta.attrs & ATTR_DIRECTORY != 0 {
                add(OsStr::new(name), meta.attrs & ATTR_HIDDEN != 0);
            }
        },
        filemar_fs::control::Control::never(),
    )
}

fn failed(e: &dyn std::fmt::Display) -> Subfolders {
    Subfolders::Failed(filemar_i18n::tf!("nav.cannot_read_folder", e))
}
