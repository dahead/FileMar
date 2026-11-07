//! Previews of the focused item: the preview pane right of the list (Alt+P) and quick look (Space), both showing
//! images, text, JSON and Markdown (documents with a system thumbnail show that). Quick look leaves other types with
//! a system preview handler (Windows: PDF, Office, mail) to it. Files are read by one worker per
//! preview that always takes the newest request, so moving quickly through a list never queues up reads.

mod formats;
mod highlight;
mod load;
pub mod quick_look;
mod render;

pub use quick_look::QuickLook;

use crate::theme::{Palette, metrics as m};
use egui::{Rect, Ui};
use filemar_core::i18n::t;
use filemar_platform::Platform;
use filemar_platform::preview_host::HostState;
use load::Loaded;
use render::TextView;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

enum Content {
    Nothing,
    Loading,
    Text(TextView),
    Image {
        texture: egui::TextureHandle,
        original: Option<(u32, u32)>,
    },
    Message(String),
    /// Shown by the system's preview handler in a native window over the area [`Preview::body`] reserves.
    Native,
}

struct Request {
    id: u64,
    path: PathBuf,
    is_dir: bool,
}

pub struct Preview {
    platform: &'static dyn Platform,
    target: Option<(PathBuf, bool)>,
    content: Content,
    requests: Option<Sender<Request>>,
    results: Option<Receiver<(u64, Loaded)>>,
    request_id: u64,
    /// Types with a system preview handler are left to it (quick look).
    native: bool,
    /// The state of the native preview, drawn below it (spinner, failure message).
    pub native_state: HostState,
    /// Where the native preview goes, set by the last [`Preview::body`].
    native_area: Option<Rect>,
}

impl Preview {
    /// `native`: let the system's preview handlers show the types they handle.
    pub fn new(platform: &'static dyn Platform, native: bool) -> Self {
        Self {
            platform,
            target: None,
            content: Content::Nothing,
            requests: None,
            results: None,
            request_id: 0,
            native,
            native_state: HostState::Hidden,
            native_area: None,
        }
    }

    /// The area for the native preview of [`Preview::target`] (logical points), when it shows one.
    pub fn native_area(&self) -> Option<Rect> {
        self.native_area.filter(|_| matches!(self.content, Content::Native))
    }

    pub fn target(&self) -> Option<&Path> {
        self.target.as_ref().map(|(p, _)| p.as_path())
    }

    /// Shows `target` (path, is folder); loads it when it changed.
    pub fn set_target(&mut self, ctx: &egui::Context, target: Option<(PathBuf, bool)>) {
        if self.target == target {
            return;
        }
        self.target = target;
        self.request_id += 1;
        let Some((path, is_dir)) = self.target.clone() else {
            self.content = Content::Nothing;
            return;
        };
        if self.requests.is_none() {
            self.spawn_worker(ctx.clone());
        }
        self.content = Content::Loading;
        if let Some(tx) = &self.requests {
            let _ = tx.send(Request { id: self.request_id, path, is_dir });
        }
    }

    fn spawn_worker(&mut self, ctx: egui::Context) {
        let (req_tx, req_rx) = channel::<Request>();
        let (res_tx, res_rx) = channel();
        let (platform, native) = (self.platform, self.native);
        let spawned = std::thread::Builder::new().name("preview".into()).spawn(move || {
            while let Ok(mut request) = req_rx.recv() {
                // Only the newest request matters.
                while let Ok(newer) = req_rx.try_recv() {
                    request = newer;
                }
                let loaded = load::load(platform, &request.path, request.is_dir, native);
                if res_tx.send((request.id, loaded)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        if spawned.is_ok() {
            self.requests = Some(req_tx);
            self.results = Some(res_rx);
        }
    }

    /// Takes a finished load.
    fn poll(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(rx) = &self.results else { return };
        while let Ok((id, loaded)) = rx.try_recv() {
            if id != self.request_id {
                continue;
            }
            self.content = match loaded {
                Loaded::Text { text, syntax, truncated, caption } => {
                    let mut view = render::text_view(&text, syntax, p);
                    view.truncated = truncated;
                    view.caption = caption;
                    Content::Text(view)
                }
                Loaded::Image { image, original } => {
                    let color = egui::ColorImage::from_rgba_unmultiplied(
                        [image.width as usize, image.height as usize],
                        &image.rgba,
                    );
                    let texture = ctx.load_texture("preview", color, egui::TextureOptions::LINEAR);
                    Content::Image { texture, original }
                }
                Loaded::Message(text) => Content::Message(text),
                Loaded::Native => Content::Native,
            };
        }
    }

    /// Caption under the name: image dimensions.
    pub fn caption(&self) -> Option<String> {
        match &self.content {
            Content::Image { original: Some((w, h)), .. } => Some(filemar_core::tf!("{} × {} pixels", w, h)),
            Content::Image { texture, .. } => {
                let [w, h] = texture.size();
                Some(filemar_core::tf!("{} × {} pixels", w, h))
            }
            Content::Text(view) => view.caption.clone(),
            _ => None,
        }
    }

    /// Draws the preview into the rest of `ui`; `empty` is shown when nothing is selected.
    pub fn body(&mut self, ui: &mut Ui, p: &Palette, empty: &str) {
        self.poll(&ui.ctx().clone(), p);
        let rect = ui.available_rect_before_wrap();
        self.native_area = None;
        match &mut self.content {
            Content::Nothing => render::show_message(ui, rect, empty, p),
            Content::Loading => {
                let spin = Rect::from_center_size(rect.center(), egui::vec2(20.0, 20.0));
                ui.put(spin, egui::Spinner::new().size(20.0).color(p.text_tertiary));
            }
            Content::Message(text) => render::show_message(ui, rect, text, p),
            Content::Image { texture, .. } => render::show_image(ui, rect.shrink(8.0), texture),
            Content::Text(view) => render::show_text(ui, view, view.wrap, p),
            Content::Native => {
                self.native_area = Some(rect);
                match self.native_state {
                    HostState::Failed => render::show_message(ui, rect, t("No preview available"), p),
                    HostState::Shown => {}
                    HostState::Hidden | HostState::Loading => {
                        let spin = Rect::from_center_size(rect.center(), egui::vec2(20.0, 20.0));
                        ui.put(spin, egui::Spinner::new().size(20.0).color(p.text_tertiary));
                    }
                }
            }
        }
    }

    /// The preview pane: name of the item, its caption and the preview.
    pub fn pane(&mut self, ui: &mut Ui, p: &Palette) {
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            if let Some(path) = self.target() {
                let name = path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy());
                ui.add(egui::Label::new(egui::RichText::new(name).size(m::FONT_BODY + 2.0).color(p.text)).truncate());
                if let Some(caption) = self.caption() {
                    ui.label(egui::RichText::new(caption).small().color(p.text_secondary));
                }
                ui.add_space(6.0);
            }
            self.body(ui, p, t("Select a file to preview it."));
        });
    }
}
