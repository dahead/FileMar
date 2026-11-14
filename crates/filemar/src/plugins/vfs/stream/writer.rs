//! Writing an entry's contents in chunks: one write is on its way while the caller fills the next chunk, each
//! sent after the last one's answer, so the plugin gets them in order and memory stays at two chunks. The last
//! write finishes the entry ([`Writer::finish`]); a writer dropped before that tells the plugin to discard it.

use super::{CHUNK, Flying, StreamError, Target};
use filemar_plugin_api::abi::{WRITE_CREATE, WRITE_DISCARD, WRITE_FINISH, WRITE_TRUNCATE};
use filemar_plugin_host::client::{Answer, AskWhat, OwnedValue};
use std::io;
use std::path::Path;

/// Writes an entry from an offset on.
pub struct Writer {
    target: Target,
    stop: Box<dyn Fn() -> bool + Send>,
    chunk: usize,
    /// Where the next write starts.
    offset: u64,
    /// Flags of the next write (the first creates and truncates).
    flags: u32,
    buffer: Vec<u8>,
    flying: Option<Flying>,
    /// Nothing is to discard: the entry is finished, or the plugin failed a write and knows.
    closed: bool,
    /// A write failed or the caller left: no further write is sent.
    broken: bool,
}

impl Writer {
    /// Writes the node `path` of the node type `node_type` anew from its start (created when it is missing);
    /// `stop` ends it early.
    pub fn create(
        path: &Path,
        node_type: &str,
        stop: impl Fn() -> bool + Send + 'static,
    ) -> Result<Writer, StreamError> {
        Writer::over(Target::of_type(path, node_type)?, None, Box::new(stop))
    }

    /// Writes the entry of `target`: anew, or on from `resume_at`, keeping what it holds before (needs a level
    /// that can seek).
    pub fn over(
        target: Target,
        resume_at: Option<u64>,
        stop: Box<dyn Fn() -> bool + Send>,
    ) -> Result<Writer, StreamError> {
        if !target.can_write() || (resume_at.is_some() && !target.can_seek()) {
            return Err(StreamError::Unsupported { reading: false });
        }
        let flags = if resume_at.is_some() { 0 } else { WRITE_CREATE | WRITE_TRUNCATE };
        let (chunk, offset, buffer) = (CHUNK, resume_at.unwrap_or(0), Vec::new());
        Ok(Writer { target, stop, chunk, offset, flags, buffer, flying: None, closed: false, broken: false })
    }

    /// Sends `bytes` per write.
    #[cfg(test)]
    pub fn chunk_size(mut self, bytes: usize) -> Writer {
        self.chunk = bytes.max(1);
        self
    }

    /// Waits for the answer of the write on its way.
    fn settle(&mut self) -> Result<(), StreamError> {
        let Some(flying) = self.flying.take() else { return Ok(()) };
        let answer = self.target.wait(&flying, &*self.stop);
        let answer = match answer {
            Ok(Answer::Done) => return Ok(()),
            Ok(_) => Err(StreamError::NoAnswer(self.target.plugin.clone())),
            Err(e) => Err(e),
        };
        // The plugin gave the entry up with its error; for a caller that left, the entry is still discarded.
        self.broken = true;
        self.closed = answer != Err(StreamError::Stopped);
        answer
    }

    /// Sends the first `count` bytes of the buffer as the next write, with `values` for the node.
    fn send(&mut self, count: usize, flags: u32, values: Vec<OwnedValue>) -> Result<(), StreamError> {
        self.settle()?;
        let rest = self.buffer.split_off(count);
        let bytes = std::mem::replace(&mut self.buffer, rest);
        let (offset, flags) = (self.offset, self.flags | flags);
        self.offset += bytes.len() as u64;
        self.flags = 0;
        self.flying = Some(self.target.start(AskWhat::Write { offset, bytes: bytes.into(), flags, values }));
        Ok(())
    }

    /// Appends `bytes` to the entry.
    pub fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), StreamError> {
        if self.broken {
            return Err(StreamError::Stopped);
        }
        self.buffer.extend_from_slice(bytes);
        while self.buffer.len() >= self.chunk {
            self.send(self.chunk, 0, Vec::new())?;
        }
        Ok(())
    }

    /// Sends what is left as the last write and waits until the plugin committed the entry.
    pub fn finish(self) -> Result<(), StreamError> {
        self.finish_with(Vec::new())
    }

    /// [`Writer::finish`] that also sets the node's `values` (following the fields of its container's profile).
    pub fn finish_with(mut self, values: Vec<OwnedValue>) -> Result<(), StreamError> {
        if self.broken {
            return Err(StreamError::Stopped);
        }
        self.send(self.buffer.len(), WRITE_FINISH, values)?;
        self.settle()?;
        self.closed = true;
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        if let Some(flying) = self.flying.take() {
            self.target.jobs.cancel(flying.call);
        }
        // Nobody waits for the answer.
        let (offset, flags) = (self.offset, WRITE_DISCARD);
        let discard = AskWhat::Write { offset, bytes: Vec::new().into(), flags, values: Vec::new() };
        drop(self.target.start(discard));
    }
}

impl io::Write for Writer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_chunk(buf)?;
        Ok(buf.len())
    }

    /// Nothing: the bytes leave in whole chunks, the rest with [`Writer::finish`].
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Memory, pattern};
    use super::*;
    use filemar_plugin_api::abi::{CAN_SEEK, CAN_WRITE};

    fn writer(memory: &Memory, capabilities: u32, resume_at: Option<u64>) -> Result<Writer, StreamError> {
        let target = Target::with(Box::new(memory.clone()), capabilities);
        Writer::over(target, resume_at, Box::new(|| false))
    }

    #[test]
    fn an_entry_is_written_in_chunks_and_committed_by_the_last_write() {
        let memory = Memory::default();
        let mut w = writer(&memory, CAN_WRITE, None).unwrap().chunk_size(1000);
        for part in pattern(2500).chunks(333) {
            w.write_chunk(part).unwrap();
        }
        assert_eq!(memory.committed(), None);
        w.finish().unwrap();
        assert_eq!(memory.committed(), Some(pattern(2500)));
        let create = WRITE_CREATE | WRITE_TRUNCATE;
        assert_eq!(memory.writes(), [(0, 1000, create), (1000, 1000, 0), (2000, 500, WRITE_FINISH)]);
    }

    #[test]
    fn the_last_write_carries_the_values() {
        let memory = Memory::default();
        let mut w = writer(&memory, CAN_WRITE, None).unwrap().chunk_size(2);
        w.write_chunk(b"abc").unwrap();
        w.finish_with(vec![OwnedValue::None, OwnedValue::Number(7)]).unwrap();
        assert_eq!(memory.values(), [vec![], vec![OwnedValue::None, OwnedValue::Number(7)]]);
    }

    #[test]
    fn a_small_entry_is_one_write_and_an_empty_one_too() {
        let memory = Memory::default();
        let mut w = writer(&memory, CAN_WRITE, None).unwrap();
        w.write_chunk(b"abc").unwrap();
        w.finish().unwrap();
        let all = WRITE_CREATE | WRITE_TRUNCATE | WRITE_FINISH;
        assert_eq!((memory.writes(), memory.committed()), (vec![(0, 3, all)], Some(b"abc".to_vec())));
        let memory = Memory::default();
        writer(&memory, CAN_WRITE, None).unwrap().finish().unwrap();
        assert_eq!((memory.writes(), memory.committed()), (vec![(0, 0, all)], Some(Vec::new())));
    }

    #[test]
    fn a_writer_dropped_before_its_end_discards_the_entry() {
        let memory = Memory::default();
        let mut w = writer(&memory, CAN_WRITE, None).unwrap().chunk_size(100);
        w.write_chunk(&pattern(250)).unwrap();
        drop(w);
        assert_eq!(memory.writes().last().copied(), Some((200, 0, WRITE_DISCARD)));
        assert_eq!(memory.committed(), None);
    }

    #[test]
    fn going_on_at_an_offset_keeps_the_entry_and_needs_seek() {
        let memory = Memory::holding(pattern(600));
        let refused = Err(StreamError::Unsupported { reading: false });
        assert_eq!(writer(&memory, CAN_WRITE, Some(600)).map(|_| ()), refused);
        assert_eq!(writer(&memory, CAN_SEEK, None).map(|_| ()), refused);
        let mut w = writer(&memory, CAN_WRITE | CAN_SEEK, Some(600)).unwrap();
        w.write_chunk(&pattern(1000)[600..]).unwrap();
        w.finish().unwrap();
        assert_eq!((memory.writes(), memory.committed()), (vec![(600, 400, WRITE_FINISH)], Some(pattern(1000))));
    }

    #[test]
    fn the_plugins_error_ends_the_writing_without_a_discard() {
        let memory = Memory::default().failing_at(100);
        let mut w = writer(&memory, CAN_WRITE, None).unwrap().chunk_size(100);
        w.write_chunk(&pattern(200)).unwrap();
        assert_eq!(w.write_chunk(&pattern(100)), Err(StreamError::Failed("broken".into())));
        assert_eq!(w.write_chunk(b"x"), Err(StreamError::Stopped));
        drop(w);
        assert!(memory.writes().iter().all(|&(_, _, flags)| flags & WRITE_DISCARD == 0), "{:?}", memory.writes());
    }
}
