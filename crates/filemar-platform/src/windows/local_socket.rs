//! Local sockets on Windows: named pipes of this user alone ([`super::pipe_security`]: named after the user's
//! SID, only this user may connect, a client refuses a pipe another user created). A name is taken by its first
//! instance, so a second listener of the same name fails. All I/O is overlapped, so a time limit can end a read or
//! write that waits for a silent or hung other end.

use super::pipe_security::{self, PipeSecurity};
use super::util::{OwnedHandle, WinIo, win32_error};
use std::io::{self, Read, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE,
    WAIT_TIMEOUT,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows::core::PCWSTR;

/// Buffer size of each pipe direction (a hint: larger messages pass in parts).
const BUFFER: u32 = 64 * 1024;

/// How long [`Stream::connect`] waits while every instance of the pipe is busy.
const BUSY_WAIT: Duration = Duration::from_secs(2);

/// How long a server end waits on drop for the client to read the last answer and hang up.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

/// The Windows session of this process, as part of a name: a name of one session (single instance) is not met by
/// the same user's processes in another RDP session, whose windows would open on the other desktop.
pub fn session_tag() -> String {
    format!("-s{}", pipe_security::session())
}

/// A listening pipe.
pub struct Listener {
    name: Vec<u16>,
    security: PipeSecurity,
    /// The instance the next client connects to (made ahead, so a client never finds no instance).
    next: Mutex<Option<Pipe>>,
}

impl Listener {
    /// Listens as `name`. Fails while another process listens under this name.
    pub fn bind(name: &str) -> io::Result<Listener> {
        let (name, security) = (pipe_security::pipe_name(name)?, PipeSecurity::new()?);
        let first = create_instance(&name, &security, true)?;
        Ok(Listener { name, security, next: Mutex::new(Some(first)) })
    }

    /// The next connection.
    pub fn accept(&self) -> io::Result<Stream> {
        let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
        let pipe = match next.take() {
            Some(pipe) => pipe,
            None => create_instance(&self.name, &self.security, false)?,
        };
        // SAFETY: `ov` and its event outlive the operation (`overlapped` waits for it to end).
        let connected = overlapped(pipe.0.0, None, |ov| unsafe { ConnectNamedPipe(pipe.0.0, Some(ov)) });
        match connected {
            Ok(_) => {}
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_CONNECTED.0 as i32) => {}
            Err(e) => return Err(e),
        }
        *next = create_instance(&self.name, &self.security, false).ok();
        Ok(Stream::new(pipe, true))
    }
}

/// One connection. `&Stream` reads and writes too, so two threads can share it.
pub struct Stream {
    pipe: Pipe,
    /// Time limit of each read and write in milliseconds; 0 = none.
    timeout_ms: AtomicU32,
    /// The listener's end: on drop it waits (briefly) until the client has read everything and hung up.
    server: bool,
}

impl Stream {
    fn new(pipe: Pipe, server: bool) -> Stream {
        Stream { pipe, timeout_ms: AtomicU32::new(0), server }
    }

    /// Connects to the process listening as `name`, if this user created that pipe.
    pub fn connect(name: &str) -> io::Result<Stream> {
        let name = pipe_security::pipe_name(name)?;
        let start = Instant::now();
        let handle = loop {
            // SAFETY: `name` is NUL-terminated. Identification only: the other end cannot act as this user.
            let opened = unsafe {
                CreateFileW(
                    PCWSTR(name.as_ptr()),
                    (GENERIC_READ | GENERIC_WRITE).0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    None,
                )
            };
            match opened {
                Ok(handle) => break Pipe(OwnedHandle(handle)),
                Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && start.elapsed() < BUSY_WAIT => {
                    // SAFETY: `name` is NUL-terminated.
                    let _ = unsafe { WaitNamedPipeW(PCWSTR(name.as_ptr()), 100) };
                }
                Err(e) => return Err(win32_error(&e)),
            }
        };
        if !pipe_security::owned_by_this_user(handle.0.0)? {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the pipe belongs to another user"));
        }
        Ok(Stream::new(handle, false))
    }

    /// Reads and writes fail with `TimedOut` when they cannot finish within `timeout`.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        let ms = timeout.map_or(0, |t| t.as_millis().clamp(1, u128::from(INFINITE - 1)) as u32);
        self.timeout_ms.store(ms, Ordering::Relaxed);
        Ok(())
    }

    fn timeout(&self) -> Option<Duration> {
        let ms = self.timeout_ms.load(Ordering::Relaxed);
        (ms != 0).then(|| Duration::from_millis(u64::from(ms)))
    }
}

impl Read for &Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let handle = self.pipe.0.0;
        let len = buf.len().min(u32::MAX as usize);
        // SAFETY: `buf` outlives the operation (`overlapped` waits for it to end).
        let read =
            overlapped(handle, self.timeout(), |ov| unsafe { ReadFile(handle, Some(&mut buf[..len]), None, Some(ov)) });
        match read {
            // The other end hung up: the end of the stream.
            Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE.0 as i32) => Ok(0),
            other => other.map(|n| n as usize),
        }
    }
}

impl Write for &Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let handle = self.pipe.0.0;
        let len = buf.len().min(u32::MAX as usize);
        // SAFETY: `buf` outlives the operation (`overlapped` waits for it to end).
        overlapped(handle, self.timeout(), |ov| unsafe { WriteFile(handle, Some(&buf[..len]), None, Some(ov)) })
            .map(|n| n as usize)
    }

    /// Writes are complete when they return: nothing to flush.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Closing the server's end may lose an answer the client has not read yet: wait for it to hang up (every
        // client reads its answer and then closes).
        if self.server {
            self.timeout_ms.store(DRAIN_TIMEOUT.as_millis() as u32, Ordering::Relaxed);
            let mut rest = [0u8; 256];
            while matches!((&*self).read(&mut rest), Ok(n) if n > 0) {}
        }
    }
}

/// A pipe handle; kernel handles may be used from any thread.
struct Pipe(OwnedHandle);

// SAFETY: a kernel handle is not tied to a thread; `OwnedHandle` closes it once.
unsafe impl Send for Pipe {}
unsafe impl Sync for Pipe {}

fn create_instance(name: &[u16], security: &PipeSecurity, first: bool) -> io::Result<Pipe> {
    let attributes = security.attributes();
    let first = if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
    // SAFETY: `name` is NUL-terminated, `attributes` and its descriptor live through the call.
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            Some(&attributes),
        )
    };
    if handle.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    Ok(Pipe(OwnedHandle(handle)))
}

/// Runs one overlapped operation on `handle` (`start` begins it with the given OVERLAPPED) and waits for it, at
/// most `timeout`: then it is cancelled, and waited for until the system no longer uses its buffer.
fn overlapped(
    handle: HANDLE,
    timeout: Option<Duration>,
    start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
) -> io::Result<u32> {
    // SAFETY: a manual-reset event without name or security, closed by `OwnedHandle`.
    let event = OwnedHandle(unsafe { CreateEventW(None, true, false, None) }.io()?);
    let mut ov = OVERLAPPED { hEvent: event.0, ..Default::default() };
    let mut done = 0u32;
    match start(&mut ov) {
        Ok(()) => {}
        Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
            let ms = timeout.map_or(INFINITE, |t| t.as_millis().clamp(1, u128::from(INFINITE - 1)) as u32);
            // SAFETY: `event` is a valid event handle.
            if unsafe { WaitForSingleObject(event.0, ms) } == WAIT_TIMEOUT {
                // SAFETY: `ov` belongs to the operation started above.
                let _ = unsafe { CancelIoEx(handle, Some(&ov)) };
                // SAFETY: waits until the system is done with `ov` and the buffer.
                let finished = unsafe { GetOverlappedResult(handle, &ov, &mut done, true) };
                // It may have completed just before the cancellation.
                return finished.map(|()| done).map_err(|_| io::ErrorKind::TimedOut.into());
            }
        }
        Err(e) => return Err(win32_error(&e)),
    }
    // SAFETY: the operation has ended (or ended right away); `ov` holds its result.
    unsafe { GetOverlappedResult(handle, &ov, &mut done, true) }.io()?;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(test: &str) -> String {
        format!("test-{test}-{}", std::process::id())
    }

    #[test]
    fn a_name_is_taken_once() {
        let name = name("once");
        let _first = Listener::bind(&name).unwrap();
        assert!(Listener::bind(&name).is_err());
    }

    /// `set_read_timeout` did nothing on Windows: a silent client kept a reader waiting for good.
    #[test]
    fn a_silent_client_times_out() {
        let name = name("silent");
        let listener = Listener::bind(&name).unwrap();
        let _client = Stream::connect(&name).unwrap();
        let conn = listener.accept().unwrap();
        conn.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let start = Instant::now();
        let error = (&conn).read(&mut [0u8; 1]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(2));
        conn.set_read_timeout(None).unwrap();
        std::mem::forget(conn); // its drop would wait for the client
    }

    #[test]
    fn messages_pass_both_ways_and_the_last_answer_is_not_lost() {
        let name = name("pass");
        let listener = Listener::bind(&name).unwrap();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let conn = listener.accept().unwrap();
                let mut message = vec![0u8; 200_000];
                (&conn).read_exact(&mut message).unwrap();
                message.reverse();
                (&conn).write_all(&message).unwrap();
            }
        });
        for _ in 0..2 {
            let client = Stream::connect(&name).unwrap();
            client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let message: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
            (&client).write_all(&message).unwrap();
            let mut answer = vec![0u8; message.len()];
            (&client).read_exact(&mut answer).unwrap();
            answer.reverse();
            assert_eq!(answer, message);
        }
        server.join().unwrap();
    }

    #[test]
    fn no_pipe_no_connection() {
        assert!(Stream::connect(&name("none")).is_err());
    }
}
