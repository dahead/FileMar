//! Network changes (an address or a link came or went): a netlink route socket, read on its own thread.

use rustix::net::netlink::SocketAddrNetlink;
use rustix::net::{AddressFamily, RecvFlags, SocketType, bind, recv, socket};

/// Multicast groups: links, IPv4 and IPv6 addresses (`RTMGRP_LINK | RTMGRP_IPV4_IFADDR | RTMGRP_IPV6_IFADDR`).
const GROUPS: u32 = 0x1 | 0x10 | 0x100;

/// Calls `changed` after every batch of network changes, from a thread of its own, for the process' lifetime.
pub(super) fn watch(changed: Box<dyn Fn() + Send>) {
    let spawned = std::thread::Builder::new().name("network-watch".into()).spawn(move || {
        // Protocol `None` = `NETLINK_ROUTE`.
        let fd = match socket(AddressFamily::NETLINK, SocketType::RAW, None) {
            Ok(fd) => fd,
            Err(e) => return crate::common::diagnostic(format_args!("network changes: no netlink socket: {e}")),
        };
        if let Err(e) = bind(&fd, &SocketAddrNetlink::new(0, GROUPS)) {
            return crate::common::diagnostic(format_args!("network changes: cannot listen: {e}"));
        }
        let mut buf = vec![0u8; 8192];
        loop {
            match recv(&fd, &mut buf[..], RecvFlags::empty()) {
                Ok(_) => {}
                // A burst overran the receive buffer (ENOBUFS), or a signal came: messages were lost, so the
                // network changed in some way; only other errors end the watch.
                Err(rustix::io::Errno::NOBUFS | rustix::io::Errno::INTR) => {}
                Err(_) => return,
            }
            // One change sends several messages: read what is already there, then report once.
            while recv(&fd, &mut buf[..], RecvFlags::DONTWAIT).is_ok() {}
            changed();
        }
    });
    if let Err(e) = spawned {
        crate::common::diagnostic(format_args!("network changes: {e}"));
    }
}
