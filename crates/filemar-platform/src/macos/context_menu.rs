//! The system's entries for the selected files in a menu of their own: "Share…" and the services installed
//! programs, Automator and Shortcuts offer for them. What the Finder adds only for itself no other program gets.
//!
//! macOS fills in the services while the menu opens, by asking the view with the keyboard whether it can hand over
//! files. [`ServicesSource`] is that view, without a size: it has the keyboard as long as the menu is open.

use super::file_url;
use crate::common::report;
use crate::{PlatformError, PlatformFailure};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{
    AnyThread as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, Message as _, define_class, msg_send,
};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSPasteboard, NSPasteboardType,
    NSPasteboardTypeFileURL, NSResponder, NSServicesMenuRequestor, NSSharingServicePicker, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSProcessInfo, NSRect, NSString, NSURL};
use std::cell::RefCell;
use std::io;
use std::path::PathBuf;

/// The older type for files, which many services still name.
const FILE_NAMES: &str = "NSFilenamesPboardType";

define_class!(
    /// Hands the selected files to the service chosen in the menu.
    // SAFETY: `NSView` asks nothing of a subclass that draws nothing, and the class has no `Drop`.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "FilemarServicesSource"]
    #[ivars = Retained<NSArray<NSURL>>]
    struct ServicesSource;

    // SAFETY: the superclass conforms to it.
    unsafe impl NSObjectProtocol for ServicesSource {}

    // SAFETY: the method has the protocol's signature.
    unsafe impl NSServicesMenuRequestor for ServicesSource {
        #[unsafe(method(writeSelectionToPasteboard:types:))]
        fn write_selection(&self, pasteboard: &NSPasteboard, _types: &NSArray<NSPasteboardType>) -> bool {
            pasteboard.clearContents();
            let files: Vec<_> = self.ivars().iter().map(ProtocolObject::from_retained).collect();
            pasteboard.writeObjects(&NSArray::from_retained_slice(&files))
        }
    }

    impl ServicesSource {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        /// Files go out, nothing comes back: a service that replaces the selection is not offered.
        #[unsafe(method_id(validRequestorForSendType:returnType:))]
        fn valid_requestor(
            &self,
            sent: Option<&NSPasteboardType>,
            returned: Option<&NSPasteboardType>,
        ) -> Option<Retained<AnyObject>> {
            let files = sent.is_some_and(|sent| file_types().iter().any(|known| **known == *sent));
            (files && returned.is_none()).then(|| self.retain().into())
        }
    }
);

/// The pasteboard types services ask for when they take files; `NSURL` writes both.
fn file_types() -> [Retained<NSPasteboardType>; 2] {
    // SAFETY: a constant of the framework.
    [unsafe { NSPasteboardTypeFileURL }.into(), NSString::from_str(FILE_NAMES)]
}

/// A menu shown, kept until the next one: the chosen entry works with its parts after the menu closed.
struct ShownMenu {
    source: Retained<ServicesSource>,
    _share: Retained<NSSharingServicePicker>,
}

impl Drop for ShownMenu {
    fn drop(&mut self) {
        self.source.removeFromSuperview();
    }
}

thread_local! {
    // AppKit's objects stay on the main thread, which alone shows menus.
    static LAST: RefCell<Option<ShownMenu>> = const { RefCell::new(None) };
}

/// Shows the menu for `paths` at the pointer. Returns at once: the menu keeps the main thread in a loop of its own,
/// so it opens in the main queue's next turn, when nothing of the toolkit is under way.
pub(super) fn show(paths: &[PathBuf]) {
    let paths = paths.to_vec();
    DispatchQueue::main().exec_async(move || {
        let Some(mtm) = MainThreadMarker::new() else { return };
        if let Err(e) = open(&paths, mtm) {
            report(PlatformFailure::SystemMenuFailed(e));
        }
    });
}

fn open(paths: &[PathBuf], mtm: MainThreadMarker) -> io::Result<()> {
    let files: Vec<_> = paths.iter().map(|path| file_url::of(path)).collect::<io::Result<_>>()?;
    let files = NSArray::from_retained_slice(&files);
    let app = NSApplication::sharedApplication(mtm);
    let window = app.mainWindow().ok_or(PlatformError::ContextMenuUnavailable)?;
    let parent = window.contentView().ok_or(PlatformError::ContextMenuUnavailable)?;
    let click = click_at_pointer(&window).ok_or(PlatformError::ContextMenuUnavailable)?;

    app.registerServicesMenuSendTypes_returnTypes(&NSArray::from_retained_slice(&file_types()), &NSArray::new());
    let source = ServicesSource::alloc(mtm).set_ivars(files.clone());
    // SAFETY: `NSView`'s designated initializer.
    let source: Retained<ServicesSource> = unsafe { msg_send![super(source), initWithFrame: NSRect::ZERO] };
    // SAFETY: URLs can be shared.
    let share =
        unsafe { NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), files.cast_unchecked()) };

    let menu = NSMenu::new(mtm);
    menu.addItem(&share.standardShareMenuItem(mtm));
    parent.addSubview(&source);
    let focused = window.firstResponder();
    window.makeFirstResponder(Some(&source));
    NSMenu::popUpContextMenu_withEvent_forView(&menu, &click, &source);
    window.makeFirstResponder(focused.as_deref());
    LAST.set(Some(ShownMenu { source, _share: share }));
    Ok(())
}

/// A click of the right button where the pointer is, which places the menu.
fn click_at_pointer(window: &NSWindow) -> Option<Retained<NSEvent>> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::RightMouseDown,
        window.mouseLocationOutsideOfEventStream(),
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        1,
        1.0,
    )
}
