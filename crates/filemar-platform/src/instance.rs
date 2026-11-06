//! Single instance: the first process owns a local socket (Windows named pipe, Linux abstract socket); later
//! processes hand their command line to it and exit. The socket name contains the user name, so different users
//! on the same machine (terminal servers) each get their own instance.

use interprocess::local_socket::{GenericNamespaced, Listener, ListenerOptions, Stream, ToNsName, prelude::*};
use std::io::{self, Read, Write};
use std::thread::JoinHandle;

/// Largest message accepted from another instance.
const MAX_MESSAGE: u32 = 1 << 20;

pub enum Role {
    /// This is the first instance; call [`Primary::serve`] to receive the command lines of later ones.
    Primary(Primary),
    /// Another instance is running and has received our arguments.
    Secondary,
}

pub struct Primary {
    listener: Listener,
}

impl Primary {
    /// Receives the arguments of later instances on a background thread and calls `on_args` with them.
    pub fn serve(self, on_args: impl Fn(Vec<String>) + Send + 'static) -> JoinHandle<()> {
        std::thread::Builder::new()
            .name("single-instance".into())
            .spawn(move || {
                for conn in self.listener.incoming() {
                    let Ok(mut conn) = conn else { continue };
                    if let Ok(args) = receive(&mut conn) {
                        let _ = conn.write_all(b"k");
                        on_args(args);
                    }
                }
            })
            .expect("spawning the single-instance thread")
    }
}

/// Becomes the primary instance of `app_id`, or passes `args` to the running one.
pub fn acquire(app_id: &str, args: &[String]) -> io::Result<Role> {
    let name = socket_name(app_id);
    // Two attempts: an instance that is just starting may own the name before it accepts connections.
    for attempt in 0..2 {
        if send(&name, args).is_ok() {
            return Ok(Role::Secondary);
        }
        let ns = name.as_str().to_ns_name::<GenericNamespaced>()?;
        match ListenerOptions::new().name(ns).create_sync() {
            Ok(listener) => return Ok(Role::Primary(Primary { listener })),
            Err(e) if attempt == 1 => return Err(e),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(150)),
        }
    }
    unreachable!()
}

/// Like [`acquire`], but never hands the arguments to a running instance: waits (up to `timeout`) until the running
/// instance is gone and takes its place. For a restart (e.g. with administrator rights) while the old one exits.
pub fn acquire_after_exit(app_id: &str, timeout: std::time::Duration) -> io::Result<Role> {
    let name = socket_name(app_id);
    let start = std::time::Instant::now();
    loop {
        let ns = name.as_str().to_ns_name::<GenericNamespaced>()?;
        match ListenerOptions::new().name(ns).create_sync() {
            Ok(listener) => return Ok(Role::Primary(Primary { listener })),
            Err(e) if start.elapsed() >= timeout => return Err(e),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
}

fn socket_name(app_id: &str) -> String {
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    let user: String = user.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    format!("{app_id}-{user}.sock")
}

fn send(name: &str, args: &[String]) -> io::Result<()> {
    let mut stream = Stream::connect(name.to_ns_name::<GenericNamespaced>()?)?;
    let payload = args.join("\0");
    stream.write_all(&(payload.len() as u32).to_le_bytes())?;
    stream.write_all(payload.as_bytes())?;
    stream.flush()?;
    // Wait for the acknowledgment so the message is not lost when this process exits right away.
    let mut ack = [0u8; 1];
    stream.read_exact(&mut ack)
}

fn receive(conn: &mut Stream) -> io::Result<Vec<String>> {
    let mut len = [0u8; 4];
    conn.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len);
    if len > MAX_MESSAGE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
    }
    let mut payload = vec![0u8; len as usize];
    conn.read_exact(&mut payload)?;
    let text = String::from_utf8(payload).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(if text.is_empty() { Vec::new() } else { text.split('\0').map(str::to_owned).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn second_instance_hands_over_its_arguments() {
        let id = format!("filemar-test-{}", std::process::id());
        let Role::Primary(primary) = acquire(&id, &[]).unwrap() else { panic!("first must be primary") };
        let (tx, rx) = mpsc::channel();
        primary.serve(move |args| tx.send(args).unwrap());
        let args = vec!["C:\\data".to_owned(), "--new-window".to_owned(), "ä ö".to_owned()];
        assert!(matches!(acquire(&id, &args).unwrap(), Role::Secondary));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), args);
        assert!(matches!(acquire(&id, &[]).unwrap(), Role::Secondary));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), Vec::<String>::new());
    }
}
