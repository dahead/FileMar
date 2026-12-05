//! Subfolders of a folder for the breadcrumb's picker and the address completion, read on a thread of their own
//! (never on the UI thread, nor on GPUI's shared background pool) and sorted naturally. The last result is kept,
//! so opening the same picker again shows it at once – and reads the folder again, since nothing tells the picker
//! that a folder changed.

use filemar_fs::listing::natural_cmp;
use filemar_fs::listing::{DirReader, Hidden};
use filemar_fs::path::Place;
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
    last: Option<(PathBuf, Hidden, Subfolders)>,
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
    pub(crate) fn cached(&self, folder: &Path, hidden: Hidden) -> Option<Subfolders> {
        self.last.as_ref().filter(|(f, h, _)| f == folder && *h == hidden).map(|(_, _, s)| s.clone())
    }

    pub(crate) fn store(&mut self, folder: PathBuf, hidden: Hidden, result: Subfolders) {
        self.last = Some((folder, hidden, result));
    }
}

/// Reads the subfolder names of `folder` on a thread of its own: an unreachable server blocks only that thread,
/// not GPUI's shared background pool.
pub(crate) fn read_in_thread(
    folder: PathBuf,
    hidden: Hidden,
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
fn read(folder: &Path, hidden: Hidden, reader: &dyn DirReader) -> Subfolders {
    let mut dirs: Vec<(String, String)> = Vec::new();
    let mut add = |name: &OsStr| {
        let name = name.to_string_lossy().into_owned();
        dirs.push((name.to_lowercase(), name));
    };
    let place = crate::archive::place(folder.to_path_buf());
    let platform = filemar_platform::current();
    let read = match place.place() {
        Some(Place::Folder(local)) => reader.read_subfolders(local, hidden, &mut add),
        Some(Place::Remote(remote)) => remote_subfolders(remote, hidden, &mut add),
        Some(Place::ThisPc) => {
            platform.places().this_pc(&mut |name, _| add(name), &mut |_, _| {});
            Ok(())
        }
        Some(Place::Shares(server)) => platform.network().shares(server, &mut |name, _| add(name)),
        // Inside an archive, or a place without folders.
        _ => Err(std::io::ErrorKind::NotFound.into()),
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
    hidden: Hidden,
    add: &mut dyn FnMut(&OsStr),
) -> std::io::Result<()> {
    use filemar_fs::listing::Attr;
    use filemar_fs::server::RemoteHub as _;
    let fs = filemar_remote::hub().connect(&remote.server)?;
    fs.list(
        &remote.path,
        &mut |name, meta| {
            if meta.kind.is_folder() && hidden.shows(meta.attrs.has(Attr::Hidden)) {
                add(OsStr::new(name));
            }
        },
        filemar_fs::control::Control::never(),
    )
}

fn failed(e: &dyn std::fmt::Display) -> Subfolders {
    Subfolders::Failed(filemar_i18n::tf!("nav.cannot_read_folder", e))
}
