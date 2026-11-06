//! The drag & drop state of one Wayland connection and the thread that dispatches its event queue.

use super::source::Drag;
use super::target::Offer;
use crate::dnd::{DndCallback, DndEvent, DropEffect};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use std::io::{self, PipeReader, PipeWriter};
use std::os::raw::c_void;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use wayland_client::backend::{Backend, ObjectId, WaylandError};
use wayland_client::protocol::wl_data_device::WlDataDevice;
use wayland_client::protocol::wl_data_device_manager::WlDataDeviceManager;
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, EventQueue, Proxy, QueueHandle};

/// The event queue's dispatch state: everything lives in [`Shared`], which the UI thread uses as well.
pub struct Dispatcher {
    pub shared: Arc<Shared>,
}

/// One Wayland connection (winit's, shared through its `wl_display`) with the windows attached to it.
pub struct Shared {
    pub conn: Connection,
    pub qh: QueueHandle<Dispatcher>,
    pub inner: Mutex<Inner>,
    /// winit's `wl_display`, identifying the connection.
    pub display: usize,
    worker: Mutex<Option<Worker>>,
}

struct Worker {
    /// Dropping it wakes the dispatcher thread and makes it exit.
    stop: PipeWriter,
    thread: JoinHandle<()>,
}

#[derive(Default)]
pub struct Inner {
    pub windows: Vec<Win>,
    pub next_key: u64,
    pub manager: Option<WlDataDeviceManager>,
    pub seat: Option<WlSeat>,
    pub pointer: Option<WlPointer>,
    pub device: Option<WlDataDevice>,
    /// The surface under our `wl_pointer`.
    pub pointer_surface: Option<ObjectId>,
    /// Surface and serial of the primary button press that is still held (needed for `start_drag`).
    pub press: Option<(ObjectId, u32)>,
    /// The drag currently over one of our windows.
    pub offer: Option<Offer>,
    /// Dropped offers whose file list is still being read.
    pub finishing: Vec<Offer>,
    /// The drag started from one of our windows.
    pub drag: Option<Drag>,
}

/// An attached window.
pub struct Win {
    pub key: u64,
    pub surface: WlSurface,
    pub events: DndCallback,
    /// The app's last answer from `set_drop_effect`.
    pub effect: DropEffect,
}

/// An event to deliver once the state lock is released (the app may call back into the handle).
pub type Emit = Option<(DndCallback, DndEvent)>;

pub fn emit(e: Emit) {
    if let Some((events, event)) = e {
        events(event);
    }
}

/// Locks a mutex; a panic on another thread must not take drag & drop down with it.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inner {
    pub fn window(&self, key: u64) -> Option<&Win> {
        self.windows.iter().find(|w| w.key == key)
    }

    pub fn window_at(&self, surface: &ObjectId) -> Option<&Win> {
        self.windows.iter().find(|w| w.surface.id() == *surface)
    }

    /// Version of the data device manager: 3 brings drag actions (copy/move) and `finish`.
    pub fn version(&self) -> u32 {
        self.manager.as_ref().map_or(0, Proxy::version)
    }

    pub fn emit(&self, key: u64, event: DndEvent) -> Emit {
        self.window(key).map(|w| (w.events.clone(), event))
    }
}

impl Shared {
    /// Opens our side of winit's connection, binds seat and data device and starts the dispatcher thread.
    ///
    /// # Safety
    /// `display` must be winit's live `wl_display`, and every handle must be dropped (which ends the dispatcher
    /// thread, see [`Shared::shutdown`]) before winit disconnects it.
    pub unsafe fn connect(display: *mut c_void) -> Option<Arc<Shared>> {
        // SAFETY: guaranteed by the caller; the backend does not own the display and never disconnects it.
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let conn = Connection::from_backend(backend);
        let mut queue: EventQueue<Dispatcher> = conn.new_event_queue();
        let qh = queue.handle();
        let shared = Arc::new(Shared {
            conn: conn.clone(),
            qh: qh.clone(),
            inner: Mutex::new(Inner::default()),
            display: display as usize,
            worker: Mutex::new(None),
        });
        let mut state = Dispatcher { shared: shared.clone() };
        conn.display().get_registry(&qh, ());
        // First round trip: globals (binds seat and manager); second: seat capabilities (creates the pointer).
        let ready = queue.roundtrip(&mut state).is_ok() && queue.roundtrip(&mut state).is_ok();
        if !ready || lock(&shared.inner).device.is_none() {
            shared.shutdown();
            return None;
        }
        let Ok((stop_rx, stop)) = io::pipe() else {
            shared.shutdown();
            return None;
        };
        let thread = thread::Builder::new()
            .name("filemar-dnd".into())
            .spawn(move || run(queue, state, stop_rx))
            .inspect_err(|_| shared.shutdown())
            .ok()?;
        *lock(&shared.worker) = Some(Worker { stop, thread });
        Some(shared)
    }

    /// Ends the dispatcher thread and releases all objects. Called when the last window detaches.
    pub fn shutdown(&self) {
        if let Some(Worker { stop, thread }) = lock(&self.worker).take() {
            drop(stop);
            if thread.thread().id() != thread::current().id() {
                let _ = thread.join();
            }
        }
        let mut g = lock(&self.inner);
        if let Some(offer) = g.offer.take() {
            offer.offer.destroy();
        }
        for offer in g.finishing.drain(..) {
            offer.offer.destroy();
        }
        if let Some(drag) = g.drag.take() {
            drag.source.destroy();
        }
        if let Some(device) = g.device.take()
            && device.version() >= 2
        {
            device.release();
        }
        if let Some(pointer) = g.pointer.take()
            && pointer.version() >= 3
        {
            pointer.release();
        }
        if let Some(seat) = g.seat.take()
            && seat.version() >= 5
        {
            seat.release();
        }
        g.manager = None;
        g.windows.clear();
        drop(g);
        let _ = self.conn.flush();
    }

    /// Sends queued requests (made outside the dispatcher thread, which flushes on its own).
    pub fn flush(&self) {
        let _ = self.conn.flush();
    }
}

/// The dispatcher thread: reads the socket together with winit (libwayland's `prepare_read` protocol) and handles
/// our queue, until `stop` is closed or the connection fails.
fn run(mut queue: EventQueue<Dispatcher>, mut state: Dispatcher, stop: PipeReader) {
    loop {
        if queue.dispatch_pending(&mut state).is_err() {
            return;
        }
        match queue.flush() {
            Ok(()) => {}
            Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(_) => return,
        }
        let Some(guard) = queue.prepare_read() else { continue };
        let (ready, stopped) = {
            let fd = guard.connection_fd();
            let mut fds = [PollFd::new(&fd, PollFlags::IN), PollFd::new(&stop, PollFlags::IN)];
            match poll(&mut fds, None) {
                Ok(_) => (!fds[0].revents().is_empty(), !fds[1].revents().is_empty()),
                Err(Errno::INTR) => (false, false),
                Err(_) => return,
            }
        };
        if stopped {
            return; // dropping the guard cancels the read
        }
        if ready {
            match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return,
            }
        }
    }
}
