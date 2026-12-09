//! The SSH agent: [`AgentSocket`], the port through which remote reaches the user's agent (the app implements it
//! over the platform: Linux `SSH_AUTH_SOCK`, Windows the OpenSSH agent's pipe), and the connection as an async
//! stream for russh's agent client. The agent protocol is strictly request → answer, so a request is written once
//! it is complete and the whole answer is read right after it; nothing reads and writes at the same time (which a
//! synchronous Windows pipe could not do). The connection itself blocks, so each exchange runs on the runtime's
//! blocking pool and the stream only polls its end: no runtime thread ever waits for the agent.

use crate::error::RemoteError;
use std::future::Future;
use std::io::{self, Read, Write};
use std::mem;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::task::{self, JoinHandle};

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

/// A finished exchange: the connection back, and the answer (length prefix included).
type Exchanged = (Box<dyn AgentStream>, io::Result<Vec<u8>>);

/// Where the connection to the agent is.
enum Link {
    /// Free for the next request.
    Idle(Box<dyn AgentStream>),
    /// A request is being answered on the blocking pool.
    Asking(JoinHandle<Exchanged>),
    /// An exchange failed; the connection's state is unknown.
    Broken,
}

pub(crate) struct AgentPipe {
    link: Link,
    /// The request written so far (length prefix included).
    request: Vec<u8>,
    /// The last answer.
    answer: Vec<u8>,
    /// How much of `answer` the client has read.
    read: usize,
}

impl AgentPipe {
    /// The user's agent behind `socket`; `NotFound` when none runs.
    pub(crate) fn open(socket: &dyn AgentSocket) -> io::Result<AgentPipe> {
        let stream = socket.connect()?;
        Ok(AgentPipe { link: Link::Idle(stream), request: Vec::new(), answer: Vec::new(), read: 0 })
    }

    fn request_complete(&self) -> bool {
        self.request.len() >= 4
            && self.request.len() - 4 >= u32::from_be_bytes(self.request[..4].try_into().unwrap_or_default()) as usize
    }

    /// Hands the complete request to the blocking pool.
    fn ask(&mut self) -> io::Result<()> {
        let Link::Idle(mut stream) = mem::replace(&mut self.link, Link::Broken) else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let request = mem::take(&mut self.request);
        self.link = Link::Asking(task::spawn_blocking(move || {
            let answer = exchange(&mut *stream, &request);
            (stream, answer)
        }));
        Ok(())
    }

    /// Waits for the answer to the request in flight, if there is one.
    fn poll_answer(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let Link::Asking(asking) = &mut self.link else { return Poll::Ready(Ok(())) };
        let done = ready!(Pin::new(asking).poll(cx));
        self.link = Link::Broken;
        let (stream, answer) = done.map_err(io::Error::other)?;
        self.answer = answer?;
        self.read = 0;
        self.link = Link::Idle(stream);
        Poll::Ready(Ok(()))
    }
}

/// Sends a complete request and reads its answer. Blocking.
fn exchange(stream: &mut dyn AgentStream, request: &[u8]) -> io::Result<Vec<u8>> {
    stream.write_all(request)?;
    stream.flush()?;
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let n = u32::from_be_bytes(len) as usize;
    if n > MAX_FRAME {
        return Err(RemoteError::AgentAnswerTooLong.into());
    }
    let mut answer = vec![0; 4 + n];
    answer[..4].copy_from_slice(&len);
    stream.read_exact(&mut answer[4..])?;
    Ok(answer)
}

impl AsyncWrite for AgentPipe {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        ready!(this.poll_answer(cx))?;
        this.request.extend_from_slice(buf);
        if this.request_complete() {
            this.ask()?;
        }
        Poll::Ready(Ok(buf.len()))
    }

    /// Done once the agent has answered the request written.
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.get_mut().poll_answer(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl AsyncRead for AgentPipe {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if this.read == this.answer.len() {
            ready!(this.poll_answer(cx))?;
        }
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

#[cfg(test)]
mod tests;
