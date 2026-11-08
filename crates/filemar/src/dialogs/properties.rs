//! Properties dialog (Alt+Enter): type, location, size (folders counted on a worker), dates and attributes of the
//! selected items; for a single item its link target, owner, permissions (changeable), access list, version and signature where the
//! platform has them; for a single file the hash on click (algorithm from the settings), with a field to compare
//! it against a pasted hash. Everything is read on workers; the drawing is in `props_view`.

use super::{DialogEvent, pump, spawn_worker};
use crate::widgets::{InputEvent, TextInput};
use filemar_core::control::Control;
use filemar_core::folder_sizes::{self, FolderSize};
use filemar_core::hash::HashAlgorithm;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_LINK, ItemMeta};
use filemar_platform::{FileDetails, Platform};
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Task, Window};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub(super) enum Msg {
    Meta(Vec<Option<ItemMeta>>),
    /// Running or final totals of the selected folders' contents.
    Contents(FolderSize, bool),
    HashProgress(u64),
    Hash(Result<String, String>),
    /// Owner, permissions, version and signature of a single item.
    Details(FileDetails),
    /// Where a single symbolic link or junction points.
    LinkTarget(PathBuf),
    /// The permission bits were changed (new bits) or could not be.
    Mode(Result<u32, String>),
}

pub(super) enum Hash {
    Idle,
    /// Bytes read so far, and the cancel switch.
    Running(u64, Control),
    Done(String),
    Failed(String),
}

pub struct Properties {
    pub(super) platform: &'static dyn Platform,
    pub(super) paths: Vec<PathBuf>,
    pub(super) details: Option<FileDetails>,
    pub(super) link_target: Option<PathBuf>,
    pub(super) mode_error: Option<String>,
    pub(super) metas: Option<Vec<Option<ItemMeta>>>,
    pub(super) contents: Option<(FolderSize, bool)>,
    pub(super) hash: Hash,
    pub(super) compare: Option<Entity<TextInput>>,
    control: Control,
    tx: UnboundedSender<Msg>,
    _pump: Task<()>,
    _subs: Vec<Subscription>,
    pub(super) focus: FocusHandle,
    /// Selection of the values (they can be selected and copied).
    pub(super) selection: Entity<crate::widgets::selectable::Selectable>,
    /// Type name of a single item (looked up by the window's icon cache).
    pub(super) type_name: Option<String>,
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
        if let Hash::Running(_, control) = &self.hash {
            control.cancel();
        }
    }
}

impl Properties {
    /// Properties of `paths` (at least one); `type_name` is the type of a single item ("Text document").
    pub fn new(
        platform: &'static dyn Platform,
        paths: Vec<PathBuf>,
        type_name: Option<String>,
        hash_algorithm: HashAlgorithm,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, task) = pump(cx, Self::apply);
        let control = Control::new();
        let (worker_tx, worker_paths, worker_control) = (tx.clone(), paths.clone(), control.clone());
        spawn_worker("properties", move || read_all(platform, worker_paths, worker_control, worker_tx));
        Properties {
            platform,
            paths,
            details: None,
            link_target: None,
            mode_error: None,
            metas: None,
            contents: None,
            hash: Hash::Idle,
            compare: None,
            control,
            tx,
            _pump: task,
            _subs: Vec::new(),
            focus: cx.focus_handle(),
            selection: cx.new(crate::widgets::selectable::Selectable::new),
            type_name,
            hash_algorithm,
        }
    }

    fn apply(&mut self, msg: Msg, cx: &mut Context<Self>) {
        match msg {
            Msg::Meta(metas) => self.metas = Some(metas),
            Msg::Contents(size, done) => self.contents = Some((size, done)),
            Msg::HashProgress(done) => {
                if let Hash::Running(progress, _) = &mut self.hash {
                    *progress = done;
                }
            }
            Msg::Hash(Ok(hex)) => self.hash = Hash::Done(hex),
            Msg::Hash(Err(e)) if e.is_empty() => self.hash = Hash::Idle,
            Msg::Hash(Err(e)) => self.hash = Hash::Failed(e),
            Msg::Details(details) => self.details = Some(details),
            Msg::LinkTarget(target) => self.link_target = Some(target),
            Msg::Mode(Ok(mode)) => {
                self.mode_error = None;
                if let Some(d) = &mut self.details {
                    d.mode = Some(mode);
                }
            }
            Msg::Mode(Err(e)) => self.mode_error = Some(e),
        }
        cx.notify();
    }

    /// True when the single selected item is a file (the hash section is shown).
    pub(super) fn is_single_file(&self) -> bool {
        matches!(self.metas.as_deref(), Some([Some(m)]) if m.attrs & ATTR_DIRECTORY == 0)
    }

    /// Changes the permission bits on a worker (the check boxes follow when it is done).
    pub(super) fn set_mode(&mut self, mode: u32) {
        let (platform, tx, path) = (self.platform, self.tx.clone(), self.paths[0].clone());
        spawn_worker("chmod", move || {
            let result = platform
                .set_permissions(&path, mode)
                .map(|()| mode)
                .map_err(|e| filemar_core::tf!("Cannot change the permissions: {}", e));
            let _ = tx.unbounded_send(Msg::Mode(result));
        });
    }

    pub(super) fn start_hash(&mut self, cx: &mut Context<Self>) {
        let control = Control::new();
        self.hash = Hash::Running(0, control.clone());
        let (tx, path, algorithm) = (self.tx.clone(), self.paths[0].clone(), self.hash_algorithm);
        spawn_worker("file-hash", move || {
            let mut last = Instant::now();
            let result = filemar_core::hash::file_hash(&path, algorithm, &control, &mut |done| {
                if last.elapsed() >= Duration::from_millis(100) {
                    last = Instant::now();
                    let _ = tx.unbounded_send(Msg::HashProgress(done));
                }
            })
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::Interrupted {
                    String::new()
                } else {
                    filemar_core::tf!("Cannot read the file: {}", e)
                }
            });
            let _ = tx.unbounded_send(Msg::Hash(result));
        });
        cx.notify();
    }

    /// The compare field below a finished hash (created when first shown).
    pub(super) fn compare_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(field) = &self.compare {
            return field.clone();
        }
        let placeholder = filemar_core::i18n::t("Paste a hash to compare");
        let field = cx.new(|cx| TextInput::new(window, cx).with_placeholder(placeholder));
        let sub = cx.subscribe(&field, |_, _, e: &InputEvent, cx| match e {
            InputEvent::Cancel | InputEvent::Submit => cx.emit(DialogEvent::Close),
            _ => cx.notify(),
        });
        self._subs.push(sub);
        self.compare = Some(field.clone());
        field
    }
}

/// The worker: metadata of every item, details of a single one, then the folders' contents.
fn read_all(platform: &'static dyn Platform, paths: Vec<PathBuf>, control: Control, tx: UnboundedSender<Msg>) {
    let reader = platform.dir_reader();
    let mut metas = Vec::with_capacity(paths.len());
    for path in &paths {
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
            metas.push(None);
            continue;
        };
        let mut meta = None;
        reader.stat_names(dir, &[OsString::from(name)], &mut |_, m| meta = m);
        metas.push(meta);
    }
    let dirs: Vec<PathBuf> = paths
        .iter()
        .zip(&metas)
        .filter(|(_, m)| m.is_some_and(|m| m.attrs & ATTR_DIRECTORY != 0))
        .map(|(p, _)| p.clone())
        .collect();
    let link = matches!(&metas[..], [Some(m)] if m.attrs & ATTR_LINK != 0);
    let _ = tx.unbounded_send(Msg::Meta(metas));
    if let ([one], true) = (&paths[..], link)
        && let Ok(target) = std::fs::read_link(one)
    {
        let _ = tx.unbounded_send(Msg::LinkTarget(target));
    }
    if let [one] = &paths[..] {
        let _ = tx.unbounded_send(Msg::Details(platform.file_details(one)));
    }
    if dirs.is_empty() {
        return;
    }
    let mut total = FolderSize::default();
    for dir in dirs {
        let base = total;
        let result = folder_sizes::compute(&dir, reader.as_ref(), &control, &mut |s| {
            let _ = tx.unbounded_send(Msg::Contents(add(base, s), false));
        });
        let Ok(size) = result else { return };
        total = add(base, size);
    }
    let _ = tx.unbounded_send(Msg::Contents(total, true));
}

fn add(a: FolderSize, b: FolderSize) -> FolderSize {
    FolderSize { bytes: a.bytes + b.bytes, files: a.files + b.files, folders: a.folders + b.folders }
}
