//! Network changes (an IP address came or went): `NotifyAddrChange`, waited for on its own thread.

use windows::Win32::Foundation::NO_ERROR;
use windows::Win32::NetworkManagement::IpHelper::NotifyAddrChange;

/// Calls `changed` after every network address change, from a thread of its own, for the process' lifetime.
pub(super) fn watch(changed: Box<dyn Fn() + Send>) {
    let spawned = std::thread::Builder::new().name("network-watch".into()).spawn(move || {
        loop {
            // SAFETY: both arguments null: the call blocks until the next address change.
            let result = unsafe { NotifyAddrChange(std::ptr::null_mut(), std::ptr::null()) };
            if result != NO_ERROR.0 {
                return crate::common::diagnostic(format_args!("network changes: NotifyAddrChange failed ({result})"));
            }
            // A change often comes as several in a row (DHCP, IPv6): let them settle, report once.
            std::thread::sleep(std::time::Duration::from_millis(500));
            changed();
        }
    });
    if let Err(e) = spawned {
        crate::common::diagnostic(format_args!("network changes: {e}"));
    }
}
