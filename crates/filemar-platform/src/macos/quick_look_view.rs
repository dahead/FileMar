//! Quick Look's own view (`QLPreviewView`) over a part of filemar's window: PDF, Office documents, mail, films and
//! what installed applications show. It loads each file on its own, out of filemar's process, and draws its own
//! progress. Everything here runs on the main thread, where AppKit's views live.

use super::file_url;
use crate::preview_host::{HostState, NativePreview, PixelRect};
use crate::window::{NativeWindow, Repaint};
use filemar_fs::path::LocalPath;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly as _};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quick_look_ui::{QLPreviewView, QLPreviewViewStyle};
use raw_window_handle::RawWindowHandle;

/// What the view shows.
struct Shown {
    path: LocalPath,
    state: HostState,
}

/// Quick Look in one window.
pub(super) struct QuickLookView {
    /// filemar's view, which fills the window.
    parent: Retained<NSView>,
    repaint: Repaint,
    /// Made with the first preview.
    view: Option<Retained<QLPreviewView>>,
    shown: Option<Shown>,
}

impl QuickLookView {
    /// For `window`; `None` off the main thread.
    pub(super) fn attach(window: NativeWindow, repaint: Repaint) -> Option<QuickLookView> {
        MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle) = window.window else { return None };
        // SAFETY: the handle names the window's live `NSView`, and this is the main thread.
        let parent = unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<NSView>()) }?;
        Some(QuickLookView { parent, repaint, view: None, shown: None })
    }

    /// Quick Look's view inside filemar's, made if needed.
    fn view(&mut self) -> Option<Retained<QLPreviewView>> {
        if self.view.is_none() {
            let mtm = MainThreadMarker::new()?;
            // SAFETY: a new view, closed in `drop` as it does not close with the window.
            let view = unsafe {
                let style = QLPreviewViewStyle::Normal;
                let view = QLPreviewView::initWithFrame_style(QLPreviewView::alloc(mtm), NSRect::ZERO, style)?;
                view.setShouldCloseWithWindow(false);
                view.setAutostarts(false);
                view
            };
            self.parent.addSubview(&view);
            self.view = Some(view);
        }
        self.view.clone()
    }

    /// Loads `path` into `view`.
    fn load(view: &QLPreviewView, path: &LocalPath) -> HostState {
        let Ok(url) = file_url::of(path) else { return HostState::Failed };
        // SAFETY: a file's URL is an item Quick Look previews; the view keeps it.
        unsafe { view.setPreviewItem(Some(ProtocolObject::from_ref(&*url))) };
        HostState::Shown
    }

    /// `rect` in the points of filemar's view, which may count from the top or from the bottom.
    fn frame(&self, rect: PixelRect) -> NSRect {
        let scale = self.parent.window().map_or(1.0, |window| window.backingScaleFactor());
        let points = |pixels: i32| f64::from(pixels) / scale;
        let size = NSSize::new(points(rect.width), points(rect.height));
        let top = points(rect.y);
        let y = if self.parent.isFlipped() { top } else { self.parent.bounds().size.height - top - size.height };
        NSRect::new(NSPoint::new(points(rect.x), y), size)
    }

    /// Gives the keyboard back to filemar when a click had put it into the preview.
    fn release_keyboard(&self, view: &QLPreviewView) {
        let Some(window) = self.parent.window() else { return };
        let focused = window.firstResponder().and_then(|responder| responder.downcast::<NSView>().ok());
        if focused.is_some_and(|focused| focused.isDescendantOf(view)) {
            window.makeFirstResponder(Some(&self.parent));
        }
    }
}

impl NativePreview for QuickLookView {
    fn show(&mut self, path: &LocalPath, rect: PixelRect) {
        let Some(view) = self.view() else { return };
        // The window's height counts too, so the frame is compared, not the area.
        let frame = self.frame(rect);
        if view.frame() != frame {
            view.setFrame(frame);
        }
        match &mut self.shown {
            Some(shown) if shown.path == *path => {}
            shown => {
                let state = Self::load(&view, path);
                *shown = Some(Shown { path: path.clone(), state });
                view.setHidden(state != HostState::Shown);
                (self.repaint)();
            }
        }
    }

    fn hide(&mut self) {
        if self.shown.take().is_none() {
            return;
        }
        if let Some(view) = &self.view {
            self.release_keyboard(view);
            view.setHidden(true);
            // SAFETY: no item is allowed; it stops a film and frees the document.
            unsafe { view.setPreviewItem(None) };
        }
    }

    fn state(&self) -> HostState {
        self.shown.as_ref().map_or(HostState::Hidden, |shown| shown.state)
    }
}

impl Drop for QuickLookView {
    fn drop(&mut self) {
        if let Some(view) = self.view.take() {
            self.release_keyboard(&view);
            view.removeFromSuperview();
            // SAFETY: closed once, and not used afterwards.
            unsafe { view.close() };
        }
    }
}
