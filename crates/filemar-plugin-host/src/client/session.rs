//! One run of the host process: start, connect, send, read on a thread, close or kill.

use super::supervisor::Input;
use crate::protocol::{self, FromHost, SharedStream, ToHost};
use filemar_platform::local_socket::Listener;
use std::io::{self, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub struct Session {
    child: Child,
    stream: SharedStream,
    buf: Vec<u8>,
    /// The secret the host must repeat in its hello (on Windows the pipe's name is visible to other processes).
    pub token: u64,
}

impl Session {
    /// Starts the host and waits (at most `timeout`) until it connects; its messages go to `inbox` as
    /// [`Input::Host`], the end of the connection as [`Input::Lost`], both tagged with `generation`.
    pub fn start(exe: &Path, generation: u64, timeout: Duration, inbox: Sender<Input>) -> io::Result<Session> {
        let name = format!("filemar-plugins-{}-{:x}", std::process::id(), random_u64());
        let listener = Listener::bind(&name)?;
        listener.set_nonblocking(true)?;
        let token = random_u64();
        let mut child = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::null()).spawn()?;
        // One short line into the pipe's buffer: this cannot block, and dropping the pipe closes the host's input.
        let greeting = protocol::host_greeting(&name, token);
        let sent = child.stdin.take().map(|mut input| input.write_all(greeting.as_bytes()));
        if let Some(Err(e)) = sent {
            return Err(kill(&mut child, e));
        }
        let deadline = Instant::now() + timeout;
        let stream = loop {
            match listener.accept() {
                Ok(stream) => break stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(kill(&mut child, e)),
            }
            if let Some(status) = child.try_wait()? {
                return Err(io::Error::other(format!("the plugin host ended at start ({status})")));
            }
            if Instant::now() >= deadline {
                return Err(kill(&mut child, io::ErrorKind::TimedOut.into()));
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let stream = SharedStream::new(stream);
        spawn_reader(stream.clone(), generation, inbox).map_err(|e| kill(&mut child, e))?;
        Ok(Session { child, stream, buf: Vec::new(), token })
    }

    pub fn send(&mut self, request: &ToHost) -> io::Result<()> {
        let sent = protocol::write_frame(&mut self.stream, request, &mut self.buf);
        if request.carries_secrets() {
            filemar_core::secret::wipe_bytes(&mut self.buf);
        }
        sent
    }

    /// Asks the host to unload its plugins and exit; kills it if it is not gone after `grace`.
    pub fn close(mut self, grace: Duration) {
        if self.send(&ToHost::Exit).is_ok() {
            let deadline = Instant::now() + grace;
            while Instant::now() < deadline {
                if !matches!(self.child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        self.kill();
    }

    pub fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Ends a host that failed to start; returns `error` for `?`.
fn kill(child: &mut Child, error: io::Error) -> io::Error {
    let _ = child.kill();
    let _ = child.wait();
    error
}

fn spawn_reader(stream: SharedStream, generation: u64, inbox: Sender<Input>) -> io::Result<()> {
    std::thread::Builder::new().name("plugin host reader".into()).spawn(move || {
        let (mut input, mut buf) = (BufReader::new(stream), Vec::new());
        loop {
            match protocol::read_frame::<FromHost>(&mut input, &mut buf) {
                Ok(message) => {
                    if message.carries_secrets() {
                        filemar_core::secret::wipe_bytes(&mut buf);
                    }
                    if inbox.send(Input::Host(generation, message)).is_err() {
                        return;
                    }
                }
                Err(_) => {
                    let _ = inbox.send(Input::Lost(generation));
                    return;
                }
            }
        }
    })?;
    Ok(())
}

/// A number nobody can guess: std's per-process random hash keys over the time.
fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    hasher.write_u128(now.as_nanos());
    hasher.finish()
}
