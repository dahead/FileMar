//! One preview (of the pane or of quick look): the shown item, its loaded content and the worker that loads it,
//! drawn by [`Preview::body`].

use super::image_view::ImageView;
use super::load::{self, PreviewSource};
use super::loaded::Loaded;
use super::render::{TextView, message, spinner, text_view};
use super::scroll::ScrollKey;
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{Item, ItemLocation, LocalPath};
use filemar_fs::usage::Dimensions;
use filemar_i18n::t;
use filemar_platform::preview_host::HostState;
use filemar_ui_base::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, RenderImage, SharedString, Styled as _,
    Task, Window, canvas, div, px,
};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Called by the worker when a load finished.
type Wake = Arc<dyn Fn() + Send + Sync>;

pub(crate) enum Content {
    Nothing,
    Loading,
    Text(TextView),
    Image(ImageView),
    Message(SharedString),
    /// The file at this path (the item, or a server file's local copy) shown by the system's preview handler in a
    /// native window over the area the body reserves.
    Native(LocalPath),
}

/// Names one load of a preview: only the answer to the newest one is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RequestId(u64);

impl RequestId {
    fn next(self) -> RequestId {
        RequestId(self.0 + 1)
    }
}

struct Request {
    id: RequestId,
    /// Where the item lies (`None`: a virtual place, nothing to read).
    at: Option<ItemLocation>,
    kind: ItemKind,
    source: PreviewSource,
}

/// What the worker loaded for the request `id`.
struct Answer {
    id: RequestId,
    loaded: Loaded,
}

/// Owners of a [`Preview`] (pane, quick look): the body's listeners reach the preview through this.
pub(crate) trait HasPreview: 'static {
    fn preview(&mut self) -> &mut Preview;
}

pub(crate) struct Preview {
    target: Option<Item>,
    content: Content,
    requests: Option<Sender<Request>>,
    results: Option<Receiver<Answer>>,
    request_id: RequestId,
    /// Who shows the types the system has a preview handler for (the system in quick look; in the pane when the
    /// setting says so).
    source: PreviewSource,
    /// The state of the native preview, drawn below it (spinner, failure message).
    native_state: HostState,
    /// Where the native preview goes (window coordinates), set while drawing the body.
    native_area: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Images no longer shown: freed from GPUI's texture atlas at the next draw (that needs the window).
    retired: Vec<Arc<RenderImage>>,
    /// Zoom factor of the text (the pane's Ctrl+mouse wheel; 1 in quick look).
    zoom: f32,
    wake: Wake,
    _pump: Task<()>,
}

impl Preview {
    /// `source`: who shows the types the system's preview handlers handle. Finished loads notify the owner.
    pub(crate) fn new<V: HasPreview>(source: PreviewSource, cx: &mut Context<V>) -> Self {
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
            request_id: RequestId::default(),
            source,
            native_state: HostState::Hidden,
            native_area: Rc::default(),
            retired: Vec::new(),
            zoom: 1.0,
            wake,
            _pump: pump,
        }
    }

    pub(crate) fn target(&self) -> Option<&Path> {
        self.target.as_ref().map(|i| i.path.as_path())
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

    /// Who shows the types the system's preview handlers handle; reloads the shown item when that changes. Returns
    /// whether it changed.
    pub(crate) fn set_source(&mut self, source: PreviewSource) -> bool {
        if self.source == source {
            return false;
        }
        self.source = source;
        let target = self.target.take();
        self.set_target(target);
        true
    }

    /// Shows `target`; loads it when it changed. Returns whether it changed.
    pub(crate) fn set_target(&mut self, target: Option<Item>) -> bool {
        if self.target == target {
            return false;
        }
        self.target = target;
        self.request_id = self.request_id.next();
        let Some(item) = self.target.clone() else {
            self.set_content(Content::Nothing);
            return true;
        };
        if self.requests.is_none() {
            self.spawn_worker();
        }
        self.set_content(Content::Loading);
        if let Some(tx) = &self.requests {
            let at = crate::archive::item_location(&item.path);
            let _ = tx.send(Request { id: self.request_id, at, kind: item.kind, source: self.source });
        }
        true
    }

    fn set_content(&mut self, content: Content) {
        self.native_area.set(None);
        if let Content::Image(old) = std::mem::replace(&mut self.content, content) {
            self.retired.push(old.into_image());
        }
    }

    fn spawn_worker(&mut self) {
        let (req_tx, req_rx) = channel::<Request>();
        let (res_tx, res_rx) = channel();
        let wake = self.wake.clone();
        let spawned = filemar_ui_base::worker::service("preview", move || {
            while let Ok(mut request) = req_rx.recv() {
                // Only the newest request matters.
                while let Ok(newer) = req_rx.try_recv() {
                    request = newer;
                }
                let loaded = load::load(request.at.as_ref(), request.kind, request.source);
                if res_tx.send(Answer { id: request.id, loaded }).is_err() {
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
        while let Ok(Answer { id, loaded }) = rx.try_recv() {
            if id == self.request_id {
                newest = Some(loaded);
            }
        }
        let Some(loaded) = newest else { return };
        let content = match loaded {
            Loaded::Text { doc, truncated, caption } => {
                Content::Text(TextView::new(doc, truncated, caption, self.zoom))
            }
            Loaded::Image { image, size, original } => Content::Image(ImageView::new(image, size, original)),
            Loaded::Nothing(why) => Content::Message(why.to_string().into()),
            Loaded::Native(path) => Content::Native(path),
        };
        self.set_content(content);
        cx.notify();
    }

    /// Caption under the name: image dimensions or the summary of a folder, archive or table.
    pub(crate) fn caption(&self) -> Option<String> {
        match &self.content {
            Content::Image(view) => {
                let Dimensions { width, height } = view.original().unwrap_or(view.size());
                Some(filemar_i18n::tf!("preview.pixels", width, height))
            }
            Content::Text(view) => view.caption(),
            _ => None,
        }
    }

    /// The text's zoom factor (the pane's Ctrl+mouse wheel).
    pub(crate) fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom;
    }

    /// The native preview's state, drawn below it.
    pub(crate) fn set_native_state(&mut self, state: HostState) {
        self.native_state = state;
    }

    /// Whether the content zooms with the pane (not an image, which zooms itself, nor a native preview).
    pub(crate) fn zoomable(&self) -> bool {
        !matches!(self.content, Content::Image(_) | Content::Native(_))
    }

    /// Whether the loaded content is a native preview.
    pub(crate) fn shows_native(&self) -> bool {
        matches!(self.content, Content::Native(_))
    }

    /// Moves through the shown text or zoomed image by `key`; whether it moved (other content does not).
    pub(crate) fn scroll(&mut self, key: ScrollKey) -> bool {
        match &mut self.content {
            Content::Text(view) => view.scroll(key),
            Content::Image(view) => view.scroll(key),
            Content::Nothing | Content::Loading | Content::Message(_) | Content::Native(_) => false,
        }
    }

    /// The image view, when the content is an image.
    pub(crate) fn image_mut(&mut self) -> Option<&mut ImageView> {
        match &mut self.content {
            Content::Image(view) => Some(view),
            _ => None,
        }
    }

    /// The preview itself, filling its parent; `empty` is shown when nothing is selected.
    pub(crate) fn body<V: HasPreview>(
        &mut self,
        empty: &str,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> AnyElement {
        self.free_retired(window);
        let zoom = self.zoom;
        match &mut self.content {
            Content::Nothing => message(empty.to_owned(), p),
            Content::Loading => spinner(p),
            Content::Message(text) => message(text.clone(), p),
            Content::Image(view) => {
                div().size_full().p(px(8.0)).child(view.element(image_of::<V>, cx)).into_any_element()
            }
            Content::Text(view) => text_view(view, zoom, p, window),
            Content::Native(_) => {
                let area = self.native_area.clone();
                let below = match self.native_state {
                    HostState::Failed => message(t("preview.no_preview_available"), p),
                    HostState::Shown => div().into_any_element(),
                    HostState::Hidden | HostState::Loading => spinner(p),
                };
                // The canvas reports where the native window goes.
                div()
                    .size_full()
                    .relative()
                    .child(below)
                    .child(canvas(move |bounds, _, _| area.set(Some(bounds)), |_, _, _, _| {}).absolute().size_full())
                    .into_any_element()
            }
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

/// The image view of `owner`'s preview (the image's listeners reach it through this).
fn image_of<V: HasPreview>(owner: &mut V) -> Option<&mut ImageView> {
    owner.preview().image_mut()
}
