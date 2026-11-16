//! Other filemar processes of the same user and config folder ("peers", with single instance off): each process
//! listens on its own local socket (named after its process id) and leaves a marker file `<pid>` in the folder
//! `peers/` of the config folder, so the others find it. A request is one message and one answer (bytes; the app
//! decides what they mean). Markers of processes that are gone are removed by whoever finds them.

use crate::local_socket::{Listener, Stream};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// How long a request waits for the peer's answer (its UI thread answers; a hung peer must not hang this one).
const ANSWER_TIMEOUT: Duration = Duration::from_secs(15);

/// Largest message (a bundle of tabs with their histories).
const MAX_MESSAGE: u32 = 16 << 20;

/// This process as a peer: its socket and marker file (removed on drop).
pub struct PeerServer {
    listener: Option<Listener>,
    marker: PathBuf,
}

impl PeerServer {
    /// Listens on this process' socket and leaves the marker in `dir` (`<config>/peers`).
    pub fn start(app_id: &str, dir: &Path) -> io::Result<PeerServer> {
        let listener = Listener::bind(&socket_name(app_id, std::process::id()))?;
        std::fs::create_dir_all(dir)?;
        let marker = dir.join(std::process::id().to_string());
        std::fs::write(&marker, b"")?;
        Ok(PeerServer { listener: Some(listener), marker })
    }

    /// Answers requests on a background thread: `handle` gets the message and returns the answer.
    pub fn serve(&mut self, handle: impl Fn(Vec<u8>) -> Vec<u8> + Send + 'static) {
        let Some(listener) = self.listener.take() else { return };
        // One request at a time reaches `handle`, as before; only the reading runs side by side.
        let handle = Mutex::new(handle);
        let _ = crate::socket_serve::serve(listener, "peers", move |mut conn| {
            if let Ok(message) = read_message(&mut conn) {
                let answer = (handle.lock().unwrap_or_else(|e| e.into_inner()))(message);
                let _ = write_message(&mut conn, &answer);
            }
        });
    }
}

impl Drop for PeerServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.marker);
    }
}

/// Process ids of the other peers with a marker in `dir` (not checked: a request to a gone one fails).
pub fn peer_ids(dir: &Path) -> Vec<u32> {
    let own = std::process::id();
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).filter(|pid| *pid != own).collect()
}

/// Whether peer `pid` still listens (connects only; does not wait for its UI). Removes the marker of a gone one.
pub fn alive(app_id: &str, dir: &Path, pid: u32) -> bool {
    let alive = Stream::connect(&socket_name(app_id, pid)).is_ok();
    if !alive {
        forget(dir, pid);
    }
    alive
}

/// Removes the marker of a peer that no longer answers.
pub fn forget(dir: &Path, pid: u32) {
    let _ = std::fs::remove_file(dir.join(pid.to_string()));
}

/// Sends `message` to peer `pid` and waits for its answer (blocking: call it from a worker).
pub fn request(app_id: &str, pid: u32, message: &[u8]) -> io::Result<Vec<u8>> {
    request_within(app_id, pid, message, ANSWER_TIMEOUT)
}

/// [`request`] with a time limit of its own for each read and write (e.g. a short one at exit).
pub fn request_within(app_id: &str, pid: u32, message: &[u8], timeout: Duration) -> io::Result<Vec<u8>> {
    let stream = Stream::connect(&socket_name(app_id, pid))?;
    stream.set_read_timeout(Some(timeout))?;
    let mut stream = &stream;
    write_message(&mut stream, message)?;
    read_message(&mut stream)
}

/// Local sockets belong to one user ([`crate::local_socket`]), so the name needs no user in it.
fn socket_name(app_id: &str, pid: u32) -> String {
    format!("{app_id}-peer-{pid}.sock")
}

fn write_message(stream: &mut &Stream, message: &[u8]) -> io::Result<()> {
    stream.write_all(&(message.len() as u32).to_le_bytes())?;
    stream.write_all(message)?;
    stream.flush()
}

fn read_message(stream: &mut &Stream) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len);
    if len > MAX_MESSAGE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
    }
    let mut message = vec![0u8; len as usize];
    stream.read_exact(&mut message)?;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_gets_the_answer() {
        let dir = tempfile::tempdir().unwrap();
        let id = format!("filemar-peer-test-{}", std::process::id());
        let mut server = PeerServer::start(&id, dir.path()).unwrap();
        server.serve(|mut message| {
            message.reverse();
            message
        });
        assert!(peer_ids(dir.path()).is_empty(), "the own marker is not a peer");
        let answer = request(&id, std::process::id(), b"abc").unwrap();
        assert_eq!(answer, b"cba");
        // A client that says nothing does not keep the next one waiting.
        let _silent = Stream::connect(&socket_name(&id, std::process::id())).unwrap();
        assert_eq!(request(&id, std::process::id(), b"xy").unwrap(), b"yx");
        drop(server);
        assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
    }
}
