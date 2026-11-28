//! Previews of the focused item: the preview pane right of the list (Alt+P, [`pane`]) and quick look (Space,
//! [`quick_look`]), both showing images, text, JSON, Markdown, source code, tables, folder and ZIP contents and hex
//! dumps (documents with a system thumbnail show that). Quick look (and the pane with the setting
//! `pane_system_previews`) leaves other types with a system preview handler (Windows: PDF, Office, mail) to it, shown
//! in a native window ([`native`]). Files are read by one worker per preview that always takes the newest
//! request, so moving quickly through a list never queues up reads; everything is decoded and styled there.
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

mod doc;
mod formats;
mod highlight;
mod image_view;
mod load;
mod native;
pub(crate) mod pane;
pub(crate) mod quick_look;
mod render;

pub(crate) use pane::PreviewPane;
pub(crate) use quick_look::{QuickLook, QuickLookEvent};

use filemar_fs::path::LocalPath;
use filemar_platform::preview_host::HostState;
use gpui::{Bounds, Context, ListAlignment, ListState, Pixels, RenderImage, SharedString, Task, Window, px};
use load::Loaded;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Called by the worker when a load finished.
type Wake = Arc<dyn Fn() + Send + Sync>;

pub(crate) struct TextView {
    doc: Rc<doc::TextDoc>,
    caption: Option<String>,
    list: ListState,
    /// The zoom its lines were measured at (another zoom measures them again).
    zoom: f32,
}

pub(crate) enum Content {
    Nothing,
    Loading,
    Text(TextView),
    Image(image_view::ImageView),
    Message(SharedString),
    /// The file at this path (the item, or a server file's local copy) shown by the system's preview handler in a
    /// native window over the area the body reserves.
    Native(LocalPath),
}

struct Request {
    id: u64,
    path: PathBuf,
    is_dir: bool,
    native: bool,
}

/// Owners of a [`Preview`] (pane, quick look): the body's listeners reach the preview through this.
pub(crate) trait HasPreview: 'static {
    fn preview(&mut self) -> &mut Preview;
}

pub(crate) struct Preview {
    target: Option<(PathBuf, bool)>,
    content: Content,
    requests: Option<Sender<Request>>,
    results: Option<Receiver<(u64, Loaded)>>,
    request_id: u64,
    /// Types with a system preview handler are left to it (quick look; the pane when the setting says so).
    native: bool,
    /// The state of the native preview, drawn below it (spinner, failure message).
    pub(crate) native_state: HostState,
    /// Where the native preview goes (window coordinates), set while drawing the body.
    native_area: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Images no longer shown: freed from GPUI's texture atlas at the next draw (that needs the window).
    retired: Vec<Arc<RenderImage>>,
    /// Zoom factor of the text (the pane's Ctrl+mouse wheel; 1 in quick look).
    pub(crate) zoom: f32,
    wake: Wake,
    _pump: Task<()>,
}

impl Preview {
    /// `native`: let the system's preview handlers show the types they handle. Finished loads notify the owner.
    pub(crate) fn new<V: HasPreview>(native: bool, cx: &mut Context<V>) -> Self {
        use futures::StreamExt as _;
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let wake: Wake = Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        let pump = cx.spawn(async move |this, cx| {
            while rx.next().await.is_some() {
                while rx.try_recv().is_ok() {}
                if this.update(cx, |owner, cx| owner.preview().poll(cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            target: None,
            content: Content::Nothing,
            requests: None,
            results: None,
            request_id: 0,
            native,
            native_state: HostState::Hidden,
            native_area: Rc::default(),
            retired: Vec::new(),
            zoom: 1.0,
            wake,
            _pump: pump,
        }
    }

    pub(crate) fn target(&self) -> Option<&Path> {
        self.target.as_ref().map(|(p, _)| p.as_path())
    }

    /// The area for the native preview of [`Preview::target`] (window coordinates), when it shows one.
    pub(crate) fn native_area(&self) -> Option<Bounds<Pixels>> {
        self.native_area.get().filter(|_| matches!(self.content, Content::Native(_)))
    }

    /// The file the system's preview handler shows, when the loaded content is a native preview.
    pub(crate) fn native_path(&self) -> Option<&LocalPath> {
        match &self.content {
            Content::Native(path) => Some(path),
            _ => None,
        }
    }

    /// Lets the system's preview handlers show the types they handle, or not; reloads the shown item when that
    /// changes. Returns whether it changed.
    pub(crate) fn set_native(&mut self, native: bool) -> bool {
        if self.native == native {
            return false;
        }
        self.native = native;
        let target = self.target.take();
        self.set_target(target);
        true
    }

    /// Shows `target` (path, is folder); loads it when it changed. Returns whether it changed.
    pub(crate) fn set_target(&mut self, target: Option<(PathBuf, bool)>) -> bool {
        if self.target == target {
            return false;
        }
        self.target = target;
        self.request_id += 1;
        let Some((path, is_dir)) = self.target.clone() else {
            self.set_content(Content::Nothing);
            return true;
        };
        if self.requests.is_none() {
            self.spawn_worker();
        }
        self.set_content(Content::Loading);
        if let Some(tx) = &self.requests {
            let _ = tx.send(Request { id: self.request_id, path, is_dir, native: self.native });
        }
        true
    }

    fn set_content(&mut self, content: Content) {
        self.native_area.set(None);
        if let Content::Image(old) = std::mem::replace(&mut self.content, content) {
            self.retired.push(old.image);
        }
    }

    fn spawn_worker(&mut self) {
        let (req_tx, req_rx) = channel::<Request>();
        let (res_tx, res_rx) = channel();
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new().name("preview".into()).spawn(move || {
            while let Ok(mut request) = req_rx.recv() {
                // Only the newest request matters.
                while let Ok(newer) = req_rx.try_recv() {
                    request = newer;
                }
                let loaded = load::load(&request.path, request.is_dir, request.native);
                if res_tx.send((request.id, loaded)).is_err() {
                    return;
                }
                wake();
            }
        });
        if spawned.is_ok() {
            self.requests = Some(req_tx);
            self.results = Some(res_rx);
        }
    }

    /// Takes a finished load (on the UI thread, woken by the worker).
    fn poll<V: 'static>(&mut self, cx: &mut Context<V>) {
        let Some(rx) = &self.results else { return };
        let mut newest = None;
        while let Ok((id, loaded)) = rx.try_recv() {
            if id == self.request_id {
                newest = Some(loaded);
            }
        }
        let Some(loaded) = newest else { return };
        let content = match loaded {
            Loaded::Text { doc, truncated, caption } => {
                let rows = doc.lines.len() + usize::from(truncated);
                let list = ListState::new(rows, ListAlignment::Top, px(400.0));
                Content::Text(TextView { doc: Rc::new(doc), caption, list, zoom: self.zoom })
            }
            Loaded::Image { image, size, original } => {
                Content::Image(image_view::ImageView::new(image, size, original))
            }
            Loaded::Message(text) => Content::Message(text.into()),
            Loaded::Native(path) => Content::Native(path),
        };
        self.set_content(content);
        cx.notify();
    }

    /// Caption under the name: image dimensions or the summary of a folder, archive or table.
    pub(crate) fn caption(&self) -> Option<String> {
        match &self.content {
            Content::Image(view) => {
                let (w, h) = view.original.unwrap_or(view.size);
                Some(filemar_i18n::tf!("preview.pixels", w, h))
            }
            Content::Text(view) => view.caption.clone(),
            _ => None,
        }
    }

    /// Frees images that are no longer shown (needs the window: GPUI keeps them in its texture atlas).
    fn free_retired(&mut self, window: &mut Window) {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }

    /// Frees everything shown (the owner is closing or hiding the preview).
    pub(crate) fn clear(&mut self, window: &mut Window) {
        self.set_target(None);
        self.free_retired(window);
    }
}
