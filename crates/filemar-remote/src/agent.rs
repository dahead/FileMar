//! The SSH agent: [`AgentSocket`], the port through which remote reaches the user's agent (the app implements it
//! over the platform: Linux `SSH_AUTH_SOCK`, Windows the OpenSSH agent's pipe), and the connection as an async
//! stream for russh's agent client. The agent protocol is strictly request → answer, so a request is written once
//! it is complete and the whole answer is read right after it; nothing reads and writes at the same time (which a
//! synchronous Windows pipe could not do).

use crate::error::RemoteError;
use std::io::{self, Read, Write};
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// A blocking connection to the agent (a local socket or pipe).
pub trait AgentStream: Read + Write + Send {}

impl<T: Read + Write + Send> AgentStream for T {}

/// Where the user's SSH agent is reached. remote does not know the system; the app hands an implementation to
/// [`crate::install`] ([`crate::HubConfig::agent`]).
pub trait AgentSocket: Send + Sync {
    /// A new connection to the user's agent; `NotFound` when none runs. The agent answers each request before the
    /// next one is sent. Blocking.
    fn connect(&self) -> io::Result<Box<dyn AgentStream>>;
}

/// Longest answer accepted (the agent client's own limit).
const MAX_FRAME: usize = 256 * 1024;

pub(crate) struct AgentPipe {
    stream: Box<dyn AgentStream>,
    /// The request written so far (length prefix included).
    request: Vec<u8>,
    /// The answer not yet read by the client.
    answer: Vec<u8>,
    read: usize,
}

impl AgentPipe {
    /// The user's agent behind `socket`; `NotFound` when none runs.
    pub(crate) fn open(socket: &dyn AgentSocket) -> io::Result<AgentPipe> {
        let stream = socket.connect()?;
        Ok(AgentPipe { stream, request: Vec::new(), answer: Vec::new(), read: 0 })
    }

    /// Sends a complete request and reads its answer.
    fn exchange(&mut self) -> io::Result<()> {
        self.stream.write_all(&self.request)?;
        self.stream.flush()?;
        self.request.clear();
        let mut len = [0u8; 4];
        self.stream.read_exact(&mut len)?;
        let n = u32::from_be_bytes(len) as usize;
        if n > MAX_FRAME {
            return Err(RemoteError::AgentAnswerTooLong.into());
        }
        self.answer.clear();
        self.answer.extend_from_slice(&len);
        self.answer.resize(4 + n, 0);
        self.stream.read_exact(&mut self.answer[4..])?;
        self.read = 0;
        Ok(())
    }

    fn request_complete(&self) -> bool {
        self.request.len() >= 4
            && self.request.len() - 4 >= u32::from_be_bytes(self.request[..4].try_into().unwrap_or_default()) as usize
    }
}

impl AsyncWrite for AgentPipe {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.request.extend_from_slice(buf);
        if this.request_complete() {
            // A local agent answers at once: blocking here is short.
            this.exchange()?;
        }
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl AsyncRead for AgentPipe {
    fn poll_read(self: Pin<&mut Self>, _: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let rest = &this.answer[this.read..];
        if rest.is_empty() {
            // Nothing asked: an answer only follows a request, so this read would never end.
            return Poll::Ready(Err(io::ErrorKind::UnexpectedEof.into()));
        }
        let n = rest.len().min(buf.remaining());
        buf.put_slice(&rest[..n]);
        this.read += n;
        Poll::Ready(Ok(()))
    }
}
