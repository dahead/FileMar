//! Subfolders of a place for the breadcrumb's picker and the address completion, each with the place it leads to,
//! read on a thread of their own (never on the UI thread, nor on GPUI's shared background pool) and sorted naturally. The last result is kept,
//! so opening the same picker again shows it at once – and reads the folder again, since nothing tells the picker
//! that a folder changed.

use filemar_fs::listing::natural_cmp;
use filemar_fs::listing::{DirReader, Hidden};
use filemar_fs::path::Place;
use filemar_fs::transfer::IoFailure;
use std::ffi::OsStr;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Subfolders {
    Ready(Arc<Vec<Subfolder>>),
    /// The folder could not be read: the system's reason.
    Failed(IoFailure),
}

impl Subfolders {
    /// The picker's line for a folder that could not be read.
    pub(crate) fn failure_text(e: &IoFailure) -> String {
        filemar_i18n::tf!("nav.cannot_read_folder", e)
    }
}

/// A subfolder as the picker and the completion show it: its name and the place it leads to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Subfolder {
    pub(crate) name: String,
    pub(crate) place: Place,
}

/// The chevron whose picker is open: the index of its crumb and the place whose subfolders it lists.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OpenPicker {
    pub(crate) crumb: usize,
    pub(crate) folder: Place,
}

/// The subfolders read last: of which place, with or without the hidden ones.
struct LastRead {
    folder: Place,
    hidden: Hidden,
    subfolders: Subfolders,
}

#[derive(Default)]
pub(crate) struct Picker {
    last: Option<LastRead>,
    open: Option<OpenPicker>,
}

impl Picker {
    /// The chevron whose picker is open.
    pub(crate) fn open(&self) -> Option<&OpenPicker> {
        self.open.as_ref()
    }

    pub(crate) fn set_open(&mut self, open: Option<OpenPicker>) {
        self.open = open;
    }

    /// The cached subfolders of `folder`, if they were read last.
    pub(crate) fn cached(&self, folder: &Place, hidden: Hidden) -> Option<Subfolders> {
        self.last
            .as_ref()
            .filter(|last| last.folder == *folder && last.hidden == hidden)
            .map(|last| last.subfolders.clone())
    }

    pub(crate) fn store(&mut self, folder: Place, hidden: Hidden, result: Subfolders) {
        self.last = Some(LastRead { folder, hidden, subfolders: result });
    }
}

/// Reads the subfolders of `folder` on a thread of its own: an unreachable server blocks only that thread, not
/// GPUI's shared background pool.
pub(crate) fn read_in_thread(
    folder: Place,
    hidden: Hidden,
    reader: Arc<dyn DirReader>,
) -> impl Future<Output = Subfolders> + Send + 'static {
    let (tx, rx) = futures::channel::oneshot::channel();
    let spawned = filemar_ui_base::worker::start("subfolders", move || {
        let _ = tx.send(read(&folder, hidden, &*reader));
    });
    let not_started = spawned.err().map(|e| Subfolders::Failed(e.into()));
    async move {
        match not_started {
            Some(result) => result,
            // The reading thread ended without its answer.
            None => rx.await.unwrap_or_else(|e| Subfolders::Failed(std::io::Error::other(e).into())),
        }
    }
}

/// Reads the subfolders of `folder` (blocking), names only: no metadata of every entry.
fn read(folder: &Place, hidden: Hidden, reader: &dyn DirReader) -> Subfolders {
    let mut dirs: Vec<(String, Subfolder)> = Vec::new();
    let mut add = |name: &OsStr| {
        let Some(place) = folder.child(name) else { return };
        let name = name.to_string_lossy().into_owned();
        dirs.push((name.to_lowercase(), Subfolder { name, place }));
    };
    let platform = filemar_platform::current();
    let read = match folder {
        Place::Folder(local) => reader.read_subfolders(local, hidden, &mut add),
        Place::Remote(remote) => remote_subfolders(remote, hidden, &mut add),
        Place::ThisPc => {
            platform.places().this_pc().iter().for_each(|drive| add(drive.root.as_os_str()));
            Ok(())
        }
        Place::Shares(server) => platform.network().shares(server, &mut |name, _| add(name)),
        // Inside an archive (the list reads it), or a place without folders.
        Place::Archive(_) | Place::Trash | Place::Jobs | Place::Tag(_) | Place::SavedSearch(_) | Place::Compare(_) => {
            Err(std::io::ErrorKind::NotFound.into())
        }
    };
    match read {
        Ok(()) => {
            dirs.sort_by(|a, b| natural_cmp(&a.0, &b.0));
            Subfolders::Ready(Arc::new(dirs.into_iter().map(|(_, dir)| dir).collect()))
        }
        Err(e) => Subfolders::Failed(e.into()),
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
