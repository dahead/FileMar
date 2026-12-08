//! The properties dialog's workers: what they read about the items and send as messages.

use super::items::Subject;
use super::msg::{Msg, PageMsg};
use filemar_fs::control::Control;
use filemar_fs::listing::{Ext, FileType, ItemMeta};
use filemar_fs::path::{ItemLocation, LocalPath};
use filemar_fs::usage::{self, FolderSize};
use futures::channel::mpsc::UnboundedSender;
use std::ffi::OsString;

/// Metadata of one item on this computer or a server (`None`: it does not exist, or it lies inside an archive).
fn stat(item: &ItemLocation) -> Option<ItemMeta> {
    match item {
        ItemLocation::Local(path) => stat_local(path),
        ItemLocation::Remote(remote) => remote_fs(remote).and_then(|fs| fs.stat(&remote.path)).ok().map(|m| m.meta),
        ItemLocation::InArchive(_) => None,
    }
}

/// Metadata of one item on this computer (`None`: it does not exist). A drive root (`/`, `C:\`) has no parent
/// folder to read it from and is read directly.
fn stat_local(path: &LocalPath) -> Option<ItemMeta> {
    let (Some(dir), Some(name)) = (path.folder(), path.file_name()) else {
        return filemar_fs::listing::stat_std(path);
    };
    let mut meta = None;
    filemar_platform::current().dir_reader().stat_names(&dir, &[OsString::from(name)], &mut |_, m| meta = m);
    meta
}

/// The first worker: metadata of every item; with several items the totals of the folders among them (of drives:
/// their capacity and free space).
pub(super) fn read_all(items: Vec<ItemLocation>, subject: Subject, control: Control, tx: UnboundedSender<Msg>) {
    let platform = filemar_platform::current();
    // One round trip per item on a server: a closed dialog stops it.
    let mut metas: Vec<Option<ItemMeta>> = Vec::with_capacity(items.len());
    for item in &items {
        if control.is_cancelled() {
            return;
        }
        metas.push(stat(item));
    }
    if items.iter().any(ItemLocation::is_remote) {
        // A server's folders are not walked for their totals (one listing per folder over the network).
        let _ = tx.unbounded_send(Msg::Meta(metas));
        return;
    }
    if subject == Subject::Volumes {
        let _ = tx.unbounded_send(Msg::Meta(metas));
        if items.len() > 1 {
            let drives = items.iter().filter_map(ItemLocation::local);
            let total = drives.filter_map(|p| platform.places().disk_space(p)).sum();
            let _ = tx.unbounded_send(Msg::TotalSpace(total));
        }
        return;
    }
    let dirs: Vec<LocalPath> = items
        .iter()
        .zip(&metas)
        .filter(|(_, m)| m.is_some_and(|m| m.kind.is_folder()))
        .filter_map(|(item, _)| item.local().cloned())
        .collect();
    let _ = tx.unbounded_send(Msg::Meta(metas));
    if items.len() == 1 || dirs.is_empty() {
        return;
    }
    let reader = platform.dir_reader();
    let mut total = FolderSize::default();
    for dir in dirs {
        let base = total;
        let result = usage::folder_sizes(&dir, reader.as_ref(), &control, &mut |s| {
            let _ = tx.unbounded_send(Msg::Total(base + s, false));
        });
        let Ok(size) = result else { return };
        total = base + size;
    }
    let _ = tx.unbounded_send(Msg::Total(total, true));
}

/// The worker of one page: type name, link target, details, then the folder's contents.
pub(super) fn read_page(
    item: &ItemLocation,
    subject: Subject,
    generation: u64,
    control: &Control,
    tx: &UnboundedSender<Msg>,
) {
    let platform = filemar_platform::current();
    let send = |msg| {
        let _ = tx.unbounded_send(Msg::Page(generation, msg));
    };
    let path = match item {
        ItemLocation::Local(path) => path,
        ItemLocation::Remote(remote) => return read_remote_page(remote, send),
        // An item inside an archive has nothing the system can read.
        ItemLocation::InArchive(_) => return,
    };
    let Some(meta) = stat_local(path) else { return };
    let is_dir = meta.kind.is_folder();
    if let Some(name) = platform.icons().type_name(&FileType::of_path(meta.kind, path)) {
        send(PageMsg::TypeName(name));
    }
    if meta.kind.is_link()
        && let Ok(target) = std::fs::read_link(path)
    {
        send(PageMsg::LinkTarget(target));
    }
    if control.is_cancelled() {
        return;
    }
    send(PageMsg::Details(platform.items().file_details(path)));
    if let Ok(tags) = platform.tags().read(path)
        && !tags.is_empty()
    {
        send(PageMsg::Tags(tags));
    }
    if subject == Subject::Volumes {
        // A drive is not counted file by file: its capacity and free space say how full it is.
        if let Some(space) = platform.places().disk_space(path) {
            send(PageMsg::Space(space));
        }
        return;
    }
    if !is_dir {
        return;
    }
    let reader = platform.dir_reader();
    let result = usage::folder_sizes(path, reader.as_ref(), control, &mut |s| {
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
    Ok(filemar_remote::hub().connect(&remote.server)?)
}

/// The page of an item on a server: its type, owner, group and permissions as the server reports them.
fn read_remote_page(remote: &filemar_fs::server::RemotePath, send: impl Fn(PageMsg)) {
    let platform = filemar_platform::current();
    let Ok(meta) = remote_fs(remote).and_then(|fs| fs.stat(&remote.path)) else { return };
    let ty = if meta.is_dir() { FileType::Folder } else { FileType::File(Ext::of_name(remote.name())) };
    if let Some(name) = platform.icons().type_name(&ty) {
        send(PageMsg::TypeName(name));
    }
    let details =
        filemar_platform::FileDetails { owner: meta.owner, group: meta.group, mode: meta.mode, ..Default::default() };
    send(PageMsg::Details(details));
}
