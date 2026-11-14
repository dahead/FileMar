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
    HashProgress(u64),
    Hash(Result<String, String>),
    /// Owner, permissions, version and signature.
    Details(FileDetails),
    /// Where a symbolic link or junction points.
    LinkTarget(PathBuf),
    TypeName(String),
    /// Capacity and free space of a drive.
    Space(DiskSpace),
    /// The permission bits were changed (new bits) or could not be.
    Mode(Result<u32, String>),
    /// The plugins' sections: (title, label / value rows).
    Plugins(Vec<(String, Vec<(String, String)>)>),
    /// What a plugin's node has (title / text rows, its label first), or why its plugin did not say.
    Node(Result<Vec<(String, String)>, String>),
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
    pub compare: Option<(Entity<TextInput>, Subscription)>,
    /// The plugins' sections of the item (Properties providers).
    pub plugins: Vec<(String, Vec<(String, String)>)>,
    /// A plugin's node: what it has (title / text rows, its label first), or why its plugin did not say.
    pub node: Option<Result<Vec<(String, String)>, String>>,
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
    /// Algorithm of the hash on click (setting).
    pub(super) hash_algorithm: HashAlgorithm,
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
                    PageMsg::HashProgress(done) => {
                        if let Hash::Running(progress, _) = &mut page.hash {
                            *progress = done;
                        }
                    }
                    PageMsg::Hash(Ok(hex)) => page.hash = Hash::Done(hex),
                    PageMsg::Hash(Err(e)) if e.is_empty() => page.hash = Hash::Idle,
                    PageMsg::Hash(Err(e)) => page.hash = Hash::Failed(e),
                    PageMsg::Details(details) => page.details = Some(details),
                    PageMsg::LinkTarget(target) => page.link_target = Some(target),
                    PageMsg::TypeName(name) => page.type_name = Some(name),
                    PageMsg::Space(space) => page.space = Some(space),
                    PageMsg::Mode(Ok(mode)) => {
                        page.mode_error = None;
                        if let Some(d) = &mut page.details {
                            d.mode = Some(mode);
                        }
                    }
                    PageMsg::Mode(Err(e)) => page.mode_error = Some(e),
                    PageMsg::Plugins(sections) => page.plugins = sections,
                    PageMsg::Node(node) => page.node = Some(node),
                }
            }
        }
        cx.notify();
    }

    /// What the shown page of a plugin's node says, and the titles of the plugins' sections below it (self-test).
    pub fn bench_node(&self) -> Option<BenchNode> {
        let page = self.page.as_ref()?;
        Some((page.node.clone()?, page.plugins.iter().map(|(title, _)| title.clone()).collect()))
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
            let (generation, volume, all) = (self.generation, self.volumes, self.paths.clone());
            spawn_worker("properties-item", move || {
                if is_node(&path) {
                    return read_node_page(&path, &all, generation, &worker_control, &tx);
                }
                read_page(platform, &path, volume, generation, &worker_control, &tx);
                // The plugins' sections last: a plugin may take a moment.
                let is_dir = path.is_dir();
                if !worker_control.is_cancelled() && !volume {
                    let ext = crate::plugins::providers::ext_of(&path);
                    let about = crate::plugins::providers::About::file(&path, &ext, is_dir);
                    let stop = || worker_control.is_cancelled();
                    let sections = crate::plugins::providers::properties(&about, &all, &stop);
                    if !sections.is_empty() {
                        let _ = tx.unbounded_send(Msg::Page(generation, PageMsg::Plugins(sections)));
                    }
                }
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
                compare: None,
                plugins: Vec::new(),
                node: None,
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

    /// True when the shown page is a file (the hash section is shown).
    pub(super) fn page_is_file(&self) -> bool {
        self.page.as_ref().and_then(|p| self.meta(p.index)).is_some_and(|m| m.attrs & ATTR_DIRECTORY == 0)
    }

    /// Changes the permission bits on a worker (the check boxes follow when it is done).
    pub(super) fn set_mode(&mut self, mode: u32) {
        let Some(page) = &self.page else { return };
        let (platform, tx, path, generation) =
            (self.platform, self.tx.clone(), self.paths[page.index].clone(), self.generation);
        spawn_worker("chmod", move || {
            let result = platform
                .set_permissions(&path, mode)
                .map(|()| mode)
                .map_err(|e| filemar_core::tf!("Cannot change the permissions: {}", e));
            let _ = tx.unbounded_send(Msg::Page(generation, PageMsg::Mode(result)));
        });
    }

    pub(super) fn start_hash(&mut self, cx: &mut Context<Self>) {
        let Some(page) = &mut self.page else { return };
        let control = Control::new();
        page.hash = Hash::Running(0, control.clone());
        let (tx, path, algorithm, generation) =
            (self.tx.clone(), self.paths[page.index].clone(), self.hash_algorithm, self.generation);
        spawn_worker("file-hash", move || {
            let mut last = Instant::now();
            let send = |msg| {
                let _ = tx.unbounded_send(Msg::Page(generation, msg));
            };
            let result = filemar_core::hash::file_hash(&path, algorithm, &control, &mut |done| {
                if last.elapsed() >= Duration::from_millis(100) {
                    last = Instant::now();
                    send(PageMsg::HashProgress(done));
                }
            })
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::Interrupted {
                    String::new()
                } else {
                    filemar_core::tf!("Cannot read the file: {}", e)
                }
            });
            send(PageMsg::Hash(result));
        });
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
        let placeholder = filemar_core::i18n::t("Paste a hash to compare");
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
    let metas: Vec<Option<ItemMeta>> = paths.iter().map(|p| stat(platform, p)).collect();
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
/// What the page of a plugin's node says – its rows, or why its plugin did not say – and the titles of the
/// plugins' sections below it (self-test).
pub type BenchNode = (Result<Vec<(String, String)>, String>, Vec<String>);

/// Whether `path` names a node of a plugin (nothing on the disk).
pub(super) fn is_node(path: &Path) -> bool {
    filemar_core::virtual_folder::vfs_level(path).is_some()
}

/// The page of a plugin's node: what it has as its plugin states it now, then the plugins' sections for it (asked
/// by the extension of its label). The dialog's close ends the waits.
fn read_node_page(path: &Path, all: &[PathBuf], generation: u64, control: &Control, tx: &UnboundedSender<Msg>) {
    use crate::plugins::vfs::{address, contents::Subject, facts};
    let send = |msg| {
        let _ = tx.unbounded_send(Msg::Page(generation, msg));
    };
    let stop = || control.is_cancelled();
    let subject = match Subject::of(path, &stop) {
        Ok(subject) => subject,
        Err(e) => return send(PageMsg::Node(Err(e.text()))),
    };
    let Some(plugin) = filemar_core::virtual_folder::vfs_level(path).map(|level| level.plugin) else { return };
    let described = address::describe(path, &stop).ok().flatten().map(|d| d.address).filter(|a| !a.is_empty());
    let address = described.or_else(|| address::joined(path)).unwrap_or_default();
    let stat = &subject.stat;
    let fields = facts::fields_of(path);
    let node =
        facts::Node { plugin, label: stat.label(), node_type: stat.node_type(), address: &address, fields: &fields };
    send(PageMsg::Node(Ok(facts::rows(&node, |field| stat.value(field)))));
    if control.is_cancelled() {
        return;
    }
    let about = crate::plugins::providers::About { path, ext: &subject.ext, dir: stat.is_container(), node: true };
    let sections = crate::plugins::providers::properties(&about, all, &stop);
    if !sections.is_empty() {
        send(PageMsg::Plugins(sections));
    }
}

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

fn add(a: FolderSize, b: FolderSize) -> FolderSize {
    FolderSize {
        bytes: a.bytes + b.bytes,
        allocated: a.allocated + b.allocated,
        files: a.files + b.files,
        folders: a.folders + b.folders,
    }
}
