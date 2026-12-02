//! The properties dialog's workers: what they read about the items and send as messages.

use super::msg::{Msg, PageMsg};
use filemar_fs::control::Control;
use filemar_fs::listing::{ATTR_DIRECTORY, ATTR_LINK, ItemMeta};
use filemar_fs::usage::{self, FolderSize};
use filemar_platform::DiskSpace;
use futures::channel::mpsc::UnboundedSender;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Metadata of one item (`None`: it does not exist). A drive root (`/`, `C:\`) has no parent folder to read it
/// from and is read directly.
fn stat(path: &Path) -> Option<ItemMeta> {
    let platform = filemar_platform::current();
    if let Some(remote) = filemar_fs::server::RemotePath::parse(path) {
        return remote_fs(&remote).and_then(|fs| fs.stat(&remote.path)).ok().map(|m| m.meta);
    }
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return filemar_fs::listing::stat_std(path);
    };
    let mut meta = None;
    platform.dir_reader().stat_names(dir, &[OsString::from(name)], &mut |_, m| meta = m);
    meta
}

/// The first worker: metadata of every item; with several items the totals of the folders among them (of drives:
/// their capacity and free space).
pub(super) fn read_all(paths: Vec<PathBuf>, volumes: bool, control: Control, tx: UnboundedSender<Msg>) {
    let platform = filemar_platform::current();
    // One round trip per item on a server: a closed dialog stops it.
    let mut metas: Vec<Option<ItemMeta>> = Vec::with_capacity(paths.len());
    for path in &paths {
        if control.is_cancelled() {
            return;
        }
        metas.push(stat(path));
    }
    if paths.iter().any(|p| filemar_fs::server::is_remote(p)) {
        // A server's folders are not walked for their totals (one listing per folder over the network).
        let _ = tx.unbounded_send(Msg::Meta(metas));
        return;
    }
    if volumes {
        let _ = tx.unbounded_send(Msg::Meta(metas));
        if paths.len() > 1 {
            let mut total = DiskSpace { total: 0, free: 0 };
            let drives = paths.iter().filter_map(|p| crate::archive::local_path(p));
            for space in drives.filter_map(|p| platform.places().disk_space(&p)) {
                total.total += space.total;
                total.free += space.free;
            }
            let _ = tx.unbounded_send(Msg::TotalSpace(total));
        }
        return;
    }
    let dirs: Vec<PathBuf> = paths
        .iter()
        .zip(&metas)
        .filter(|(_, m)| m.is_some_and(|m| m.attrs & ATTR_DIRECTORY != 0))
        .map(|(p, _)| p.clone())
        .collect();
    let _ = tx.unbounded_send(Msg::Meta(metas));
    if paths.len() == 1 || dirs.is_empty() {
        return;
    }
    let reader = platform.dir_reader();
    let mut total = FolderSize::default();
    for dir in dirs {
        let base = total;
        let result = usage::folder_sizes(&dir, reader.as_ref(), &control, &mut |s| {
            let _ = tx.unbounded_send(Msg::Total(add(base, s), false));
        });
        let Ok(size) = result else { return };
        total = add(base, size);
    }
    let _ = tx.unbounded_send(Msg::Total(total, true));
}

/// The worker of one page: type name, link target, details, then the folder's contents.
pub(super) fn read_page(path: &Path, volume: bool, generation: u64, control: &Control, tx: &UnboundedSender<Msg>) {
    let platform = filemar_platform::current();
    let send = |msg| {
        let _ = tx.unbounded_send(Msg::Page(generation, msg));
    };
    if let Some(remote) = filemar_fs::server::RemotePath::parse(path) {
        return read_remote_page(&remote, send);
    }
    // An item inside an archive has nothing the system can read.
    let Some(path) = crate::archive::local_path(path) else { return };
    let Some(meta) = stat(&path) else { return };
    let is_dir = meta.attrs & ATTR_DIRECTORY != 0;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let Some(name) = platform.icons().type_name(if is_dir { "" } else { &ext }, is_dir) {
        send(PageMsg::TypeName(name));
    }
    if meta.attrs & ATTR_LINK != 0
        && let Ok(target) = std::fs::read_link(&path)
    {
        send(PageMsg::LinkTarget(target));
    }
    if control.is_cancelled() {
        return;
    }
    send(PageMsg::Details(platform.items().file_details(&path)));
    if let Ok(Some(value)) = platform.tags().read(&path) {
        send(PageMsg::Tags(value));
    }
    if volume {
        // A drive is not counted file by file: its capacity and free space say how full it is.
        if let Some(space) = platform.places().disk_space(&path) {
            send(PageMsg::Space(space));
        }
        return;
    }
    if !is_dir {
        return;
    }
    let reader = platform.dir_reader();
    let result = usage::folder_sizes(&path, reader.as_ref(), control, &mut |s| {
        send(PageMsg::Contents(s, false));
    });
    if let Ok(size) = result {
        send(PageMsg::Contents(size, true));
    }
}

/// The shared connection of a server.
pub(super) fn remote_fs(
    remote: &filemar_fs::server::RemotePath,
) -> std::io::Result<std::sync::Arc<dyn filemar_fs::server::RemoteFs>> {
    use filemar_fs::server::RemoteHub as _;
    filemar_remote::hub().connect(&remote.server)
}

/// The page of an item on a server: its type, owner, group and permissions as the server reports them.
fn read_remote_page(remote: &filemar_fs::server::RemotePath, send: impl Fn(PageMsg)) {
    let platform = filemar_platform::current();
    let Ok(meta) = remote_fs(remote).and_then(|fs| fs.stat(&remote.path)) else { return };
    let ext = remote.name().rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    if let Some(name) = platform.icons().type_name(if meta.is_dir() { "" } else { &ext }, meta.is_dir()) {
        send(PageMsg::TypeName(name));
    }
    let details =
        filemar_platform::FileDetails { owner: meta.owner, group: meta.group, mode: meta.mode, ..Default::default() };
    send(PageMsg::Details(details));
}

fn add(a: FolderSize, b: FolderSize) -> FolderSize {
    FolderSize {
        bytes: a.bytes + b.bytes,
        allocated: a.allocated + b.allocated,
        files: a.files + b.files,
        folders: a.folders + b.folders,
    }
}
