//! Accept loop shared by the single instance and the peers: every connection is read on a thread of its own, with
//! a time limit, so a client that connects and stays silent cannot block the ones after it.

use crate::local_socket::{Listener, Stream};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

/// How long a client may take to send its message.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(5);

/// Connections served at the same time; further ones are closed unanswered (the client fails and may retry).
const MAX_CLIENTS: usize = 8;

/// Calls `handle` for every connection to `listener`, on threads named `name`.
pub(crate) fn serve<H>(listener: Listener, name: &'static str, handle: H) -> io::Result<JoinHandle<()>>
where
    H: Fn(&Stream) + Send + Sync + 'static,
{
    let handle = Arc::new(handle);
    let active = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new().name(name.into()).spawn(move || {
        loop {
            let Ok(conn) = listener.accept() else {
                // E.g. out of file descriptors: do not spin.
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            if active.fetch_add(1, Ordering::AcqRel) >= MAX_CLIENTS
                || conn.set_read_timeout(Some(CLIENT_TIMEOUT)).is_err()
            {
                active.fetch_sub(1, Ordering::AcqRel);
                continue;
            }
            let (handle, counter) = (handle.clone(), active.clone());
            let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
                // Counted down also when `handle` panics, or the slot would stay taken for good.
                let _slot = Slot(counter);
                handle(&conn);
                conn.finish();
            });
            if spawned.is_err() {
                active.fetch_sub(1, Ordering::AcqRel);
            }
        }
    })
}

/// A taken connection slot, given back on drop.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
