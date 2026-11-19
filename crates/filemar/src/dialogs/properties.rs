//! Properties dialog (Alt+Enter). One item: its type, full path, link target, size (folders counted on a worker),
//! the four times, attributes, owner, permissions (changeable), access list, version and signature where the
//! platform has them, and for a file the hash on click (algorithm from the settings) with a field to compare it
//! against a pasted hash. Several items: a summary page (location, total size, contents) first, then one page per
//! item with everything above – Previous / Next or PgUp / PgDn page through them. Everything is read on workers;
//! the drawing is in `props_view`.

use super::{DialogEvent, pump, spawn_worker};
use crate::widgets::{InputEvent, TextInput};
use filemar_core::control::Control;
use filemar_core::folder_sizes::{self, FolderSize};
use filemar_core::hash::HashAlgorithm;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_LINK, ItemMeta};
use filemar_platform::{DiskSpace, FileDetails, Platform};
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Task, Window};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) enum Msg {
    Meta(Vec<Option<ItemMeta>>),
    /// Running or final totals of the selected folders' contents (summary page).
    Total(FolderSize, bool),
    /// Capacity and free space of the selected drives together (summary page of drives).
    TotalSpace(DiskSpace),
    /// News for the page with this generation (older pages' news is dropped).
    Page(u64, PageMsg),
}

pub(super) enum PageMsg {
    /// Running or final size of the shown folder's contents.
    Contents(FolderSize, bool),
    /// Bytes hashed so far by hash run `.0` of the page.
    HashProgress(u64, u64),
    /// The result of hash run `.0` (an empty error: cancelled).
    Hash(u64, Result<String, String>),
    /// Owner, permissions, version and signature.
    Details(FileDetails),
    /// Where a symbolic link or junction points.
    LinkTarget(PathBuf),
    TypeName(String),
    /// Capacity and free space of a drive.
    Space(DiskSpace),
    /// The permission bits were changed (new bits) or could not be.
    Mode(Result<u32, String>),
    /// The item's stored tags.
    Tags(String),
}

pub(super) enum Hash {
    Idle,
    /// Bytes read so far, and the cancel switch.
    Running(u64, Control),
    Done(String),
    Failed(String),
}

/// What is known about the item on the shown page.
pub(super) struct Page {
    /// Index into `paths`.
    pub index: usize,
    pub type_name: Option<String>,
    pub details: Option<FileDetails>,
    pub link_target: Option<PathBuf>,
    pub mode_error: Option<String>,
    pub contents: Option<(FolderSize, bool)>,
    /// A drive's capacity and free space (drives are not counted file by file).
    pub space: Option<DiskSpace>,
    pub hash: Hash,
    /// Counts the hash runs: only the newest run's messages are taken (an older, cancelled one may still report).
    hash_run: u64,
    pub compare: Option<(Entity<TextInput>, Subscription)>,
    /// The item's tags as stored (`None`: none, or not read yet).
    pub tags: Option<String>,
    /// Cancels the page's workers when another page is shown.
    control: Control,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.control.cancel();
        if let Hash::Running(_, control) = &self.hash {
            control.cancel();
        }
    }
}

pub struct Properties {
    pub(super) platform: &'static dyn Platform,
    pub(super) paths: Vec<PathBuf>,
    pub(super) metas: Option<Vec<Option<ItemMeta>>>,
    /// Totals of the summary page (several items).
    pub(super) total: Option<(FolderSize, bool)>,
    pub(super) total_space: Option<DiskSpace>,
    /// The items are drives (This PC, the navigation pane's drives): capacity and free space instead of a count.
    pub(super) volumes: bool,
    /// The shown item; `None` is the summary of several items.
    pub(super) page: Option<Page>,
    generation: u64,
    control: Control,
    tx: UnboundedSender<Msg>,
    _pump: Task<()>,
    pub(super) focus: FocusHandle,
    /// Selection of the values (they can be selected and copied); new for every page.
    pub(super) selection: Entity<crate::widgets::selectable::Selectable>,
    /// Algorithm of the hash, chosen next to it (remembered in the settings).
    pub(super) hash_algorithm: HashAlgorithm,
    /// The open drop-down (hash algorithm).
    pub(super) menus: crate::widgets::dropdown::DropdownSlot,
}

impl EventEmitter<DialogEvent> for Properties {}

impl Focusable for Properties {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for Properties {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl Properties {
    /// Properties of `paths` (at least one).
    /// Properties of `paths` (at least one); `volumes`: they are drives.
    pub fn new(
        platform: &'static dyn Platform,
        paths: Vec<PathBuf>,
        volumes: bool,
        hash_algorithm: HashAlgorithm,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, task) = pump(cx, Self::apply);
        let control = Control::new();
        let (worker_tx, worker_paths, worker_control) = (tx.clone(), paths.clone(), control.clone());
        spawn_worker("properties", move || read_all(platform, worker_paths, volumes, worker_control, worker_tx));
        let single = paths.len() == 1;
        let mut this = Properties {
            platform,
            paths,
            metas: None,
            total: None,
            total_space: None,
            volumes,
            page: None,
            generation: 0,
            control,
            tx,
            _pump: task,
            focus: cx.focus_handle(),
            selection: cx.new(crate::widgets::selectable::Selectable::new),
            hash_algorithm,
            menus: Default::default(),
        };
        if single {
            this.show(Some(0), cx);
        }
        this
    }

    fn apply(&mut self, msg: Msg, cx: &mut Context<Self>) {
        match msg {
            Msg::Meta(metas) => self.metas = Some(metas),
            Msg::Total(size, done) => self.total = Some((size, done)),
            Msg::TotalSpace(space) => self.total_space = Some(space),
            Msg::Page(generation, msg) => {
                let Some(page) = self.page.as_mut().filter(|_| generation == self.generation) else { return };
                match msg {
                    PageMsg::Contents(size, done) => page.contents = Some((size, done)),
                    PageMsg::HashProgress(run, _) | PageMsg::Hash(run, _) if run != page.hash_run => return,
                    PageMsg::HashProgress(_, done) => {
                        if let Hash::Running(progress, _) = &mut page.hash {
                            *progress = done;
                        }
                    }
                    PageMsg::Hash(_, Ok(hex)) => page.hash = Hash::Done(hex),
                    PageMsg::Hash(_, Err(e)) if e.is_empty() => page.hash = Hash::Idle,
                    PageMsg::Hash(_, Err(e)) => page.hash = Hash::Failed(e),
                    PageMsg::Details(details) => page.details = Some(details),
                    PageMsg::LinkTarget(target) => page.link_target = Some(target),
                    PageMsg::TypeName(name) => page.type_name = Some(name),
                    PageMsg::Space(space) => page.space = Some(space),
                    PageMsg::Tags(value) => page.tags = Some(value),
                    PageMsg::Mode(Ok(mode)) => {
                        page.mode_error = None;
                        if let Some(d) = &mut page.details {
                            d.mode = Some(mode);
                        }
                    }
                    PageMsg::Mode(Err(e)) => page.mode_error = Some(e),
                }
            }
        }
        cx.notify();
    }

    /// Several items: the summary and one page per item.
    pub(super) fn paged(&self) -> bool {
        self.paths.len() > 1
    }

    /// Shows item `index` (`None`: the summary) and starts reading what its page shows.
    pub(super) fn show(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.generation += 1;
        self.selection = cx.new(crate::widgets::selectable::Selectable::new);
        self.page = index.map(|index| {
            let control = Control::new();
            let (platform, tx, path, worker_control) =
                (self.platform, self.tx.clone(), self.paths[index].clone(), control.clone());
            let (generation, volume) = (self.generation, self.volumes);
            spawn_worker("properties-item", move || {
                read_page(platform, &path, volume, generation, &worker_control, &tx)
            });
            Page {
                index,
                type_name: None,
                details: None,
                link_target: None,
                mode_error: None,
                contents: None,
                space: None,
                hash: Hash::Idle,
                hash_run: 0,
                compare: None,
                tags: None,
                control,
            }
        });
        cx.notify();
    }

    /// Previous (`-1`) or next (`1`) page; the summary comes before the first item.
    pub(super) fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if !self.paged() {
            return;
        }
        // Positions: 0 = summary, 1.. = items.
        let at = self.page.as_ref().map_or(0, |p| p.index + 1) as isize;
        let to = (at + delta).clamp(0, self.paths.len() as isize);
        if to != at {
            self.show((to > 0).then(|| to as usize - 1), cx);
        }
    }

    /// The metadata of item `index`, once read.
    pub(super) fn meta(&self, index: usize) -> Option<ItemMeta> {
        self.metas.as_ref().and_then(|m| m.get(index).copied().flatten())
    }

    /// True when the shown page is a file on this computer (the hash section is shown).
    pub(super) fn page_is_file(&self) -> bool {
        let Some(page) = &self.page else { return false };
        !filemar_core::remote::is_remote(&self.paths[page.index])
            && self.meta(page.index).is_some_and(|m| m.attrs & ATTR_DIRECTORY == 0)
    }

    /// Changes the permission bits on a worker (the check boxes follow when it is done).
    pub(super) fn set_mode(&mut self, mode: u32) {
        let Some(page) = &self.page else { return };
        let (platform, tx, path, generation) =
            (self.platform, self.tx.clone(), self.paths[page.index].clone(), self.generation);
        spawn_worker("chmod", move || {
            let result = match filemar_core::remote::RemotePath::parse(&path) {
                Some(remote) => remote_fs(&remote).and_then(|fs| fs.set_mode(&remote.path, mode)),
                None => platform.set_permissions(&path, mode),
            };
            let result = result.map(|()| mode).map_err(|e| filemar_core::tf!("props.cannot_change_permissions", e));
            let _ = tx.unbounded_send(Msg::Page(generation, PageMsg::Mode(result)));
        });
    }

    pub(super) fn start_hash(&mut self, cx: &mut Context<Self>) {
        let Some(page) = &mut self.page else { return };
        // A run still going is stopped, so it neither reads on unseen nor reports into the new one.
        if let Hash::Running(_, control) = &page.hash {
            control.cancel();
        }
        page.hash_run += 1;
        let control = Control::new();
        page.hash = Hash::Running(0, control.clone());
        let (tx, path, algorithm, generation, run) =
            (self.tx.clone(), self.paths[page.index].clone(), self.hash_algorithm, self.generation, page.hash_run);
        spawn_worker("file-hash", move || {
            let mut last = Instant::now();
            let send = |msg| {
                let _ = tx.unbounded_send(Msg::Page(generation, msg));
            };
            let result = filemar_core::hash::file_hash(&path, algorithm, &control, &mut |done| {
                if last.elapsed() >= Duration::from_millis(100) {
                    last = Instant::now();
                    send(PageMsg::HashProgress(run, done));
                }
            })
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::Interrupted {
                    String::new()
                } else {
                    filemar_core::tf!("common.cannot_read_file", e)
                }
            });
            send(PageMsg::Hash(run, result));
        });
        cx.notify();
    }

    /// Chooses the hash algorithm and remembers it; a hash that runs or is shown is calculated again with it.
    pub(super) fn set_hash_algorithm(&mut self, algorithm: HashAlgorithm, cx: &mut Context<Self>) {
        if algorithm == self.hash_algorithm {
            return;
        }
        self.hash_algorithm = algorithm;
        crate::prefs::rows::update_settings(cx, |s| s.hash_algorithm = algorithm);
        let Some(page) = &mut self.page else { return };
        if !matches!(page.hash, Hash::Idle) {
            page.compare = None;
            self.start_hash(cx);
        }
        cx.notify();
    }

    pub(super) fn cancel_hash(&mut self, cx: &mut Context<Self>) {
        if let Some(Page { hash: Hash::Running(_, control), .. }) = &self.page {
            control.cancel();
        }
        cx.notify();
    }

    /// The compare field below a finished hash (created when first shown).
    pub(super) fn compare_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<TextInput>> {
        let page = self.page.as_mut()?;
        if let Some((field, _)) = &page.compare {
            return Some(field.clone());
        }
        let placeholder = filemar_core::i18n::t("props.paste_hash_compare");
        let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(placeholder));
        let sub = cx.subscribe(&field, |_, _, e: &InputEvent, cx| match e {
            InputEvent::Cancel | InputEvent::Submit => cx.emit(DialogEvent::Close),
            _ => cx.notify(),
        });
        page.compare = Some((field.clone(), sub));
        Some(field)
    }
}

/// Metadata of one item (`None`: it does not exist). A drive root (`/`, `C:\`) has no parent folder to read it
/// from and is read directly.
fn stat(platform: &'static dyn Platform, path: &Path) -> Option<ItemMeta> {
    if let Some(remote) = filemar_core::remote::RemotePath::parse(path) {
        return remote_fs(&remote).and_then(|fs| fs.stat(&remote.path)).ok().map(|m| m.meta);
    }
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return filemar_core::dir_reader::stat_std(path);
    };
    let mut meta = None;
    platform.dir_reader().stat_names(dir, &[OsString::from(name)], &mut |_, m| meta = m);
    meta
}

/// The first worker: metadata of every item; with several items the totals of the folders among them (of drives:
/// their capacity and free space).
fn read_all(
    platform: &'static dyn Platform,
    paths: Vec<PathBuf>,
    volumes: bool,
    control: Control,
    tx: UnboundedSender<Msg>,
) {
    // One round trip per item on a server: a closed dialog stops it.
    let mut metas: Vec<Option<ItemMeta>> = Vec::with_capacity(paths.len());
    for path in &paths {
        if control.is_cancelled() {
            return;
        }
        metas.push(stat(platform, path));
    }
    if paths.iter().any(|p| filemar_core::remote::is_remote(p)) {
        // A server's folders are not walked for their totals (one listing per folder over the network).
        let _ = tx.unbounded_send(Msg::Meta(metas));
        return;
    }
    if volumes {
        let _ = tx.unbounded_send(Msg::Meta(metas));
        if paths.len() > 1 {
            let mut total = DiskSpace { total: 0, free: 0 };
            for space in paths.iter().filter_map(|p| platform.disk_space(p)) {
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
        let result = folder_sizes::compute(&dir, reader.as_ref(), &control, &mut |s| {
            let _ = tx.unbounded_send(Msg::Total(add(base, s), false));
        });
        let Ok(size) = result else { return };
        total = add(base, size);
    }
    let _ = tx.unbounded_send(Msg::Total(total, true));
}

/// The worker of one page: type name, link target, details, then the folder's contents.
fn read_page(
    platform: &'static dyn Platform,
    path: &Path,
    volume: bool,
    generation: u64,
    control: &Control,
    tx: &UnboundedSender<Msg>,
) {
    let send = |msg| {
        let _ = tx.unbounded_send(Msg::Page(generation, msg));
    };
    if let Some(remote) = filemar_core::remote::RemotePath::parse(path) {
        return read_remote_page(platform, &remote, send);
    }
    let Some(meta) = stat(platform, path) else { return };
    let is_dir = meta.attrs & ATTR_DIRECTORY != 0;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let Some(name) = platform.type_name(if is_dir { "" } else { &ext }, is_dir) {
        send(PageMsg::TypeName(name));
    }
    if meta.attrs & ATTR_LINK != 0
        && let Ok(target) = std::fs::read_link(path)
    {
        send(PageMsg::LinkTarget(target));
    }
    if control.is_cancelled() {
        return;
    }
    send(PageMsg::Details(platform.file_details(path)));
    if let Ok(Some(value)) = platform.tags().read(path) {
        send(PageMsg::Tags(value));
    }
    if volume {
        // A drive is not counted file by file: its capacity and free space say how full it is.
        if let Some(space) = platform.disk_space(path) {
            send(PageMsg::Space(space));
        }
        return;
    }
    if !is_dir {
        return;
    }
    let reader = platform.dir_reader();
    let result = folder_sizes::compute(path, reader.as_ref(), control, &mut |s| {
        send(PageMsg::Contents(s, false));
    });
    if let Ok(size) = result {
        send(PageMsg::Contents(size, true));
    }
}

/// The shared connection of a server.
fn remote_fs(
    remote: &filemar_core::remote::RemotePath,
) -> std::io::Result<std::sync::Arc<dyn filemar_core::remote::RemoteFs>> {
    use filemar_core::remote::RemoteHub as _;
    filemar_remote::hub().connect(&remote.server)
}

/// The page of an item on a server: its type, owner, group and permissions as the server reports them.
fn read_remote_page(
    platform: &'static dyn Platform,
    remote: &filemar_core::remote::RemotePath,
    send: impl Fn(PageMsg),
) {
    let Ok(meta) = remote_fs(remote).and_then(|fs| fs.stat(&remote.path)) else { return };
    let ext = remote.name().rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    if let Some(name) = platform.type_name(if meta.is_dir() { "" } else { &ext }, meta.is_dir()) {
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
