//! Local sockets on Windows: named pipes. A pipe name is taken by its first instance, so a second listener of the
//! same name fails; a pipe's default security lets other users read it at most, not write to it.

use interprocess::local_socket::{
    self as ipc, GenericNamespaced, ListenerNonblockingMode, ListenerOptions, ToNsName, prelude::*,
};
use std::io::{self, Read, Write};
use std::time::Duration;

/// A listening pipe.
pub struct Listener(ipc::Listener);

impl Listener {
    /// Listens as `name`. Fails while another process listens under this name.
    pub fn bind(name: &str) -> io::Result<Listener> {
        Ok(Listener(ListenerOptions::new().name(name.to_ns_name::<GenericNamespaced>()?).create_sync()?))
    }

    /// The next connection.
    pub fn accept(&self) -> io::Result<Stream> {
        self.0.accept().map(Stream)
    }

    /// With `true`, [`Listener::accept`] returns `WouldBlock` instead of waiting.
    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        let mode = if nonblocking { ListenerNonblockingMode::Accept } else { ListenerNonblockingMode::Neither };
        self.0.set_nonblocking(mode)
    }
}

/// One connection. `&Stream` reads and writes too, so two threads can share it.
pub struct Stream(ipc::Stream);

impl Stream {
    /// Connects to the process listening as `name`.
    pub fn connect(name: &str) -> io::Result<Stream> {
        ipc::Stream::connect(name.to_ns_name::<GenericNamespaced>()?).map(Stream)
    }

    /// Named pipes have no time limits: a no-op. Callers that must not wait for a silent client read on a thread
    /// of their own.
    pub fn set_read_timeout(&self, _timeout: Option<Duration>) -> io::Result<()> {
        Ok(())
    }
}

impl Read for &Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&self.0).read(buf)
    }
}

impl Write for &Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&self.0).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.0).flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_one_listener_and_carries_bytes() {
        let name = format!("filemar-test-pipe-{}", std::process::id());
        let listener = Listener::bind(&name).unwrap();
        assert!(Listener::bind(&name).is_err(), "a second listener of the same name fails");
        let server = std::thread::spawn(move || {
            let stream = listener.accept().unwrap();
            let mut buf = [0u8; 5];
            (&stream).read_exact(&mut buf).unwrap();
            (&stream).write_all(b"pong:").unwrap();
            (&stream).write_all(&buf).unwrap();
            (&stream).flush().unwrap();
        });
        let client = Stream::connect(&name).unwrap();
        (&client).write_all(b"hello").unwrap();
        let mut answer = [0u8; 10];
        (&client).read_exact(&mut answer).unwrap();
        assert_eq!(&answer, b"pong:hello");
        server.join().unwrap();
        assert!(Stream::connect(&format!("{name}-nobody")).is_err(), "no listener, no connection");
    }
}
