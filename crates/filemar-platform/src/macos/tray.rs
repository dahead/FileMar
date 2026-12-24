//! The icon in the menu bar at the top of the screen (`NSStatusItem`): a click is the activation, a click with the
//! right button or with Control opens its menu.

use super::pixels;
use crate::PlatformError;
use crate::types::{TrayCallback, TrayEntryId, TrayEvent, TrayHandle, TrayItem, TraySpec};
use dispatch2::MainThreadBound;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEventMask, NSEventModifierFlags, NSEventType, NSMenu, NSMenuItem, NSStatusBar, NSStatusBarButton,
    NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSPoint, NSString};
use std::io;

/// The icon's side in points, as large as the system's own icons there.
const ICON_POINTS: f64 = 18.0;

struct Clicks {
    on_event: TrayCallback,
    menu: Retained<NSMenu>,
}

define_class!(
    /// Hears the clicks on the icon and in its menu.
    // SAFETY: `NSObject` asks nothing of its subclasses, and the class has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FilemarTrayClicks"]
    #[ivars = Clicks]
    struct ClickTarget;

    impl ClickTarget {
        #[unsafe(method(iconClicked:))]
        fn icon_clicked(&self, button: &NSStatusBarButton) {
            if wants_menu(self.mtm()) {
                // Below the icon: the button counts its height from the top.
                let below = NSPoint::new(0.0, button.bounds().size.height);
                self.ivars().menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(button));
            } else {
                (self.ivars().on_event)(TrayEvent::Activate);
            }
        }

        #[unsafe(method(entryChosen:))]
        fn entry_chosen(&self, entry: &NSMenuItem) {
            if let Ok(id) = u16::try_from(entry.tag()) {
                (self.ivars().on_event)(TrayEvent::Menu(TrayEntryId(id)));
            }
        }
    }
);

/// Whether the click being handled asks for a menu: the right button, or Control with the left one.
fn wants_menu(mtm: MainThreadMarker) -> bool {
    NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|event| {
        event.r#type() == NSEventType::RightMouseUp || event.modifierFlags().contains(NSEventModifierFlags::Control)
    })
}

/// The icon in the menu bar; dropping it takes it out.
struct StatusIcon {
    item: Retained<NSStatusItem>,
    /// The button and the menu's entries only point to it.
    _target: Retained<ClickTarget>,
}

impl Drop for StatusIcon {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

struct MacTray(MainThreadBound<StatusIcon>);

impl TrayHandle for MacTray {
    fn set_tooltip(&self, tooltip: &str) {
        self.0.get_on_main(|icon| {
            if let Some(button) = MainThreadMarker::new().and_then(|mtm| icon.item.button(mtm)) {
                button.setToolTip(Some(&NSString::from_str(tooltip)));
            }
        });
    }
}

/// Shows the icon of `spec`; on the main thread only.
pub(super) fn create(spec: &TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
    let failed = || io::Error::from(PlatformError::TrayIconFailed);
    let mtm = MainThreadMarker::new().ok_or_else(failed)?;
    let picture = pixels::native(&spec.icon, ICON_POINTS).ok_or_else(failed)?;
    let menu = NSMenu::new(mtm);
    let clicks = ClickTarget::alloc(mtm).set_ivars(Clicks { on_event, menu: menu.clone() });
    // SAFETY: `NSObject`'s `init` takes nothing and returns the object.
    let target: Retained<ClickTarget> = unsafe { msg_send![super(clicks), init] };
    for entry in &spec.menu {
        menu.addItem(&menu_item(entry, &target, mtm));
    }
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    let icon = StatusIcon { item, _target: target };
    let button = icon.item.button(mtm).ok_or_else(failed)?;
    button.setImage(Some(&picture));
    button.setToolTip(Some(&NSString::from_str(&spec.tooltip)));
    button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
    let target: &AnyObject = &icon._target;
    // SAFETY: the target has the action, which takes the button, and lives as long as the icon.
    unsafe {
        button.setTarget(Some(target));
        button.setAction(Some(sel!(iconClicked:)));
    }
    Ok(Box::new(MacTray(MainThreadBound::new(icon, mtm))))
}

fn menu_item(entry: &TrayItem, target: &ClickTarget, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    match entry {
        TrayItem::Separator => NSMenuItem::separatorItem(mtm),
        TrayItem::Entry { id, label } => {
            let (label, no_key) = (NSString::from_str(label), NSString::new());
            // SAFETY: the target has the action, which takes the menu item, and outlives the menu's use.
            let item = unsafe {
                let action = Some(sel!(entryChosen:));
                NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &label, action, &no_key)
            };
            // SAFETY: as above.
            unsafe { item.setTarget(Some(target)) };
            item.setTag(id.0 as isize);
            item
        }
    }
}
