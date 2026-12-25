//! The system's preview of one owner (quick look, the pane): a native child window over the area the preview body
//! reserves ([`filemar_platform::preview_host`], Windows preview handlers, Quick Look on macOS). The window repaints
//! the owner when the host's state changes (loading, shown, failed), so the body can draw a spinner or a message below
//! it.

use super::model::Preview;
use filemar_platform::preview_host::{NativePreview, PixelRect};
use gpui::{Bounds, Context, Pixels, Task, Window};

/// The host and the task that repaints the owner on its state changes. Dropping it removes the native window.
pub(super) struct NativeSlot {
    host: Box<dyn NativePreview>,
    _pump: Task<()>,
}

impl NativeSlot {
    /// Attaches the system's preview host to `window`; `None` where the system has none.
    pub(super) fn attach<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Option<NativeSlot> {
        use futures::StreamExt as _;
        use raw_window_handle::{HasDisplayHandle as _, HasWindowHandle as _};
        let chrome = filemar_platform::ui_thread();
        let (Ok(w), Ok(d)) = (window.window_handle(), window.display_handle()) else { return None };
        let native = filemar_platform::NativeWindow { window: w.as_raw(), display: d.as_raw() };
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let repaint: filemar_platform::Repaint = std::sync::Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        let host = chrome.preview_host()?.attach_preview_host(native, repaint)?;
        let pump = cx.spawn(async move |this, cx| {
            while rx.next().await.is_some() {
                while rx.try_recv().is_ok() {}
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Some(NativeSlot { host, _pump: pump })
    }

    /// Puts the native preview of `preview`'s target over the reserved area while `visible`, else hides it, and
    /// hands the host's state to the body. Call after the body was built this frame: until the area is known (the
    /// first frame of a native preview) this asks for one more frame.
    pub(super) fn place(&mut self, preview: &mut Preview, visible: bool, window: &mut Window) {
        preview.set_native_state(self.host.state());
        let area = preview.native_area();
        if area.is_none() && preview.shows_native() {
            window.request_animation_frame();
        }
        // The file the load handed over: the item, or a server file's local copy (the system knows nothing of a
        // server's files).
        match (area.filter(|_| visible), preview.native_path()) {
            (Some(area), Some(path)) => self.host.show(path, pixel_rect(area, window.scale_factor())),
            _ => self.host.hide(),
        }
    }

    pub(super) fn hide(&mut self) {
        self.host.hide();
    }
}

/// `rect` (window pixels) in physical pixels of the window's client area.
fn pixel_rect(rect: Bounds<Pixels>, scale: f32) -> PixelRect {
    let x0 = (f32::from(rect.origin.x) * scale).round();
    let y0 = (f32::from(rect.origin.y) * scale).round();
    let x1 = (f32::from(rect.origin.x + rect.size.width) * scale).round();
    let y1 = (f32::from(rect.origin.y + rect.size.height) * scale).round();
    PixelRect { x: x0 as i32, y: y0 as i32, width: (x1 - x0) as i32, height: (y1 - y0) as i32 }
}
