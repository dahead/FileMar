//! Network changes (an address or a link came or went): the kernel's routing socket, read on its own thread.

use rustix::io::Errno;
use rustix::net::{AddressFamily, RecvFlags, SocketType, recv, socket};
use std::ffi::c_int;

/// The messages that tell of a change; the others are about single routes, which come and go all the time.
const CHANGES: [c_int; 3] = [libc::RTM_NEWADDR, libc::RTM_DELADDR, libc::RTM_IFINFO];
/// Where a message has its type: after its length (two bytes) and its version.
const TYPE_AT: usize = 3;
/// Longer than any message.
const MESSAGE_BYTES: usize = 2048;

/// Calls `changed` after every batch of network changes, from a thread of its own, for the process' lifetime.
pub(super) fn watch(changed: Box<dyn Fn() + Send>) {
    let spawned = std::thread::Builder::new().name("network-watch".into()).spawn(move || {
        let fd = match socket(AddressFamily::ROUTE, SocketType::RAW, None) {
            Ok(fd) => fd,
            Err(e) => return crate::common::diagnostic(format_args!("network changes: no routing socket: {e}")),
        };
        let mut message = [0u8; MESSAGE_BYTES];
        loop {
            match recv(&fd, &mut message[..], RecvFlags::empty()) {
                Ok((read, _)) if !tells_change(&message[..read]) => continue,
                Ok(_) => {}
                // A burst overran the receive buffer: messages were lost, so the network changed in some way.
                Err(Errno::NOBUFS) => {}
                Err(Errno::INTR) => continue,
                Err(e) => return crate::common::diagnostic(format_args!("network changes: cannot read: {e}")),
            }
            // One change sends several messages: read what is already there, then report once.
            while recv(&fd, &mut message[..], RecvFlags::DONTWAIT).is_ok() {}
            changed();
        }
    });
    if let Err(e) = spawned {
        crate::common::diagnostic(format_args!("network changes: {e}"));
    }
}

fn tells_change(message: &[u8]) -> bool {
    message.get(TYPE_AT).is_some_and(|&kind| CHANGES.contains(&c_int::from(kind)))
}
