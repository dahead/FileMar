//! Reading an entry's contents in chunks with read-ahead: the next requests are on their way while the caller
//! works on a chunk, at most [`AHEAD`] of them, so memory stays bounded. Where the level cannot seek, each request
//! starts where the last answer ended and one is on its way at most.

use super::{CHUNK, Flying, StreamError, Target};
use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::time::Duration;

/// Requests on their way at most where the level can seek.
const AHEAD: usize = 4;

struct Asked {
    offset: u64,
    length: usize,
    flying: Flying,
}

/// Reads an entry from an offset to its end; dropping it cancels what is on its way.
pub struct Reader {
    target: Target,
    stop: Box<dyn Fn() -> bool + Send>,
    stall: Option<Duration>,
    chunk: usize,
    ahead: usize,
    /// Where the next request starts.
    next: u64,
    asked: VecDeque<Asked>,
    /// No request follows: the end was answered, or reading failed.
    ended: bool,
    /// The chunk the `io::Read` side hands out, and how much of it is taken.
    held: Vec<u8>,
    taken: usize,
}

impl Reader {
    /// Reads the entry `path` from `offset`; `stop` ends it early. An offset other than 0 needs a level that
    /// can seek.
    pub fn open(path: &Path, offset: u64, stop: impl Fn() -> bool + Send + 'static) -> Result<Reader, StreamError> {
        Reader::over(Target::of(path)?, offset, Box::new(stop))
    }

    /// Reads the entry of `target` from `offset`.
    pub fn over(target: Target, offset: u64, stop: Box<dyn Fn() -> bool + Send>) -> Result<Reader, StreamError> {
        if !target.can_read() || (offset > 0 && !target.can_seek()) {
            return Err(StreamError::Unsupported { reading: true });
        }
        let ahead = if target.can_seek() { AHEAD } else { 1 };
        let mut reader = Reader {
            target,
            stop,
            stall: None,
            chunk: CHUNK,
            ahead,
            next: offset,
            asked: VecDeque::new(),
            ended: false,
            held: Vec::new(),
            taken: 0,
        };
        reader.ask();
        Ok(reader)
    }

    /// Asks for `bytes` per request (before the first chunk is taken: the requests on their way are asked anew).
    pub fn chunk_size(mut self, bytes: usize) -> Reader {
        self.chunk = bytes.max(1);
        if let Some(first) = self.asked.front().map(|a| a.offset) {
            self.cancel();
            self.next = first;
            self.ask();
        }
        self
    }

    /// Gives up when the plugin stays silent for `limit` (for reads no user can cancel).
    pub fn stall(mut self, limit: Option<Duration>) -> Reader {
        self.stall = limit;
        self
    }

    /// Puts requests on their way up to the limit.
    fn ask(&mut self) {
        while !self.ended && self.asked.len() < self.ahead {
            let flying = self.target.read(self.next, self.chunk);
            self.asked.push_back(Asked { offset: self.next, length: self.chunk, flying });
            self.next += self.chunk as u64;
        }
    }

    fn cancel(&mut self) {
        for asked in self.asked.drain(..) {
            self.target.jobs.cancel(asked.flying.call);
        }
    }

    /// The next bytes of the entry; `None` at its end.
    pub fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
        self.next_chunk_unless(&|| false)
    }

    /// [`Reader::next_chunk`] that also ends early when `stop` becomes true.
    pub fn next_chunk_unless(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Vec<u8>>, StreamError> {
        let Some(asked) = self.asked.pop_front() else { return Ok(None) };
        let answer = self.target.wait(&asked.flying, &|| stop() || (self.stop)(), self.stall);
        let (bytes, end) = match answer.and_then(|a| self.target.bytes(a, asked.length as u64)) {
            Ok(got) => got,
            Err(e) => {
                self.ended = true;
                self.cancel();
                return Err(e);
            }
        };
        if end {
            self.ended = true;
            self.cancel();
        } else if bytes.len() < asked.length {
            // A short answer: what is on its way starts too late; ask anew from where this one ended.
            self.cancel();
            self.next = asked.offset + bytes.len() as u64;
        }
        self.ask();
        Ok((!bytes.is_empty()).then_some(bytes))
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl io::Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.taken == self.held.len() {
            match self.next_chunk()? {
                Some(chunk) => (self.held, self.taken) = (chunk, 0),
                None => return Ok(0),
            }
        }
        let n = buf.len().min(self.held.len() - self.taken);
        buf[..n].copy_from_slice(&self.held[self.taken..self.taken + n]);
        self.taken += n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Memory, pattern};
    use super::*;
    use filemar_plugin_api::abi::{CAN_READ, CAN_SEEK};
    use std::io::Read as _;

    fn read_all(memory: &Memory, capabilities: u32, chunk: usize) -> Vec<u8> {
        let target = Target::with(Box::new(memory.clone()), capabilities);
        let mut reader = Reader::over(target, 0, Box::new(|| false)).unwrap().chunk_size(chunk);
        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();
        out
    }

    #[test]
    fn an_entry_is_read_to_its_end_with_requests_ahead() {
        let memory = Memory::holding(pattern(10_000));
        assert_eq!(read_all(&memory, CAN_READ | CAN_SEEK, 1000), pattern(10_000));
        // The requests made before the chunk size was set, then one per chunk in order.
        let offsets = &memory.read_offsets()[AHEAD..];
        assert!(offsets.len() >= 10 && offsets[..10].iter().copied().eq((0..10).map(|i| i * 1000)), "{offsets:?}");
        let fresh = Memory::holding(pattern(10));
        let target = Target::with(Box::new(fresh.clone()), CAN_READ | CAN_SEEK);
        let _reader = Reader::over(target, 0, Box::new(|| false)).unwrap();
        assert_eq!(fresh.read_offsets().len(), AHEAD, "requests are on their way before the first chunk is taken");
    }

    #[test]
    fn without_seek_each_request_starts_where_the_last_answer_ended() {
        let memory = Memory::holding(pattern(2500)).answering_at_most(700);
        assert_eq!(read_all(&memory, CAN_READ, 1000), pattern(2500));
        // One request before the chunk size was set, then one at a time.
        assert_eq!(memory.read_offsets(), [0, 0, 700, 1400, 2100]);
    }

    #[test]
    fn short_answers_are_asked_anew_from_where_they_ended() {
        let memory = Memory::holding(pattern(5000)).answering_at_most(300);
        assert_eq!(read_all(&memory, CAN_READ | CAN_SEEK, 1000), pattern(5000));
    }

    #[test]
    fn an_offset_needs_a_level_that_can_seek_and_reading_one_that_can_read() {
        let target = |caps| Target::with(Box::new(Memory::holding(pattern(10))), caps);
        let refused = Err(StreamError::Unsupported { reading: true });
        assert_eq!(Reader::over(target(CAN_READ), 5, Box::new(|| false)).map(|_| ()), refused);
        assert_eq!(Reader::over(target(0), 0, Box::new(|| false)).map(|_| ()), refused);
        let mut tail = Vec::new();
        Reader::over(target(CAN_READ | CAN_SEEK), 5, Box::new(|| false)).unwrap().read_to_end(&mut tail).unwrap();
        assert_eq!(tail, pattern(10)[5..]);
    }

    #[test]
    fn a_stopped_read_and_a_dropped_reader_cancel_their_requests() {
        let memory = Memory::holding(pattern(10_000)).silent();
        let target = Target::with(Box::new(memory.clone()), CAN_READ | CAN_SEEK);
        let mut reader = Reader::over(target, 0, Box::new(|| true)).unwrap();
        assert_eq!(reader.next_chunk(), Err(StreamError::Stopped));
        assert_eq!(memory.cancelled(), AHEAD);
        let target = Target::with(Box::new(memory.clone()), CAN_READ | CAN_SEEK);
        drop(Reader::over(target, 0, Box::new(|| false)).unwrap());
        assert_eq!(memory.cancelled(), 2 * AHEAD);
    }

    #[test]
    fn the_plugins_error_ends_the_read() {
        let memory = Memory::holding(pattern(3000)).failing_at(2000);
        let target = Target::with(Box::new(memory), CAN_READ | CAN_SEEK);
        let mut reader = Reader::over(target, 0, Box::new(|| false)).unwrap().chunk_size(1000);
        assert_eq!(reader.next_chunk().map(|c| c.map(|c| c.len())), Ok(Some(1000)));
        assert_eq!(reader.next_chunk().map(|c| c.map(|c| c.len())), Ok(Some(1000)));
        assert_eq!(reader.next_chunk(), Err(StreamError::Failed("broken".into())));
        assert_eq!(reader.next_chunk(), Ok(None));
    }
}
