//! A plugin's side of the stream requests for tests: one entry kept in memory that answers reads and writes at
//! once (or never), and records what it was asked.

use super::Jobs;
use filemar_plugin_api::abi::{WRITE_DISCARD, WRITE_FINISH, WRITE_TRUNCATE};
use filemar_plugin_host::client::{Answer, Ask, AskWhat, CallId, JobMsg, OwnedValue};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

/// Bytes that differ from place to place.
pub fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 + i / 251) as u8).collect()
}

#[derive(Default)]
struct Inner {
    data: Vec<u8>,
    committed: bool,
    /// Most bytes of one read's answer (0: as many as asked).
    at_most: usize,
    /// Requests are never answered.
    silent: bool,
    /// Requests at or behind this offset fail.
    fail_at: Option<u64>,
    reads: Vec<u64>,
    writes: Vec<(u64, usize, u32)>,
    /// The values of the writes.
    values: Vec<Vec<OwnedValue>>,
    cancelled: usize,
    calls: CallId,
    /// The senders of unanswered requests, so their channels stay open.
    waiting: Vec<Sender<JobMsg>>,
}

/// The entry; clones share it.
#[derive(Clone, Default)]
pub struct Memory(Arc<Mutex<Inner>>);

impl Memory {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn holding(data: Vec<u8>) -> Memory {
        let memory = Memory::default();
        memory.inner().data = data;
        memory
    }

    pub fn answering_at_most(self, bytes: usize) -> Memory {
        self.inner().at_most = bytes;
        self
    }

    pub fn silent(self) -> Memory {
        self.inner().silent = true;
        self
    }

    pub fn failing_at(self, offset: u64) -> Memory {
        self.inner().fail_at = Some(offset);
        self
    }

    /// The offsets of the reads, in the order they were asked.
    pub fn read_offsets(&self) -> Vec<u64> {
        self.inner().reads.clone()
    }

    /// Offset, number of bytes and flags of the writes.
    pub fn writes(&self) -> Vec<(u64, usize, u32)> {
        self.inner().writes.clone()
    }

    /// The values each write carried.
    pub fn values(&self) -> Vec<Vec<OwnedValue>> {
        self.inner().values.clone()
    }

    pub fn cancelled(&self) -> usize {
        self.inner().cancelled
    }

    /// The entry's contents once a write finished it.
    pub fn committed(&self) -> Option<Vec<u8>> {
        let inner = self.inner();
        inner.committed.then(|| inner.data.clone())
    }
}

impl Jobs for Memory {
    fn start(&self, ask: Ask) -> (CallId, Receiver<JobMsg>) {
        let (tx, rx) = channel();
        let mut inner = self.inner();
        inner.calls += 1;
        let call = inner.calls;
        let mut failed = false;
        let answer = match ask.what {
            AskWhat::Read { offset, length } => {
                failed = inner.fail_at.is_some_and(|at| offset >= at);
                inner.reads.push(offset);
                let start = (offset as usize).min(inner.data.len());
                let mut length = length as usize;
                if inner.at_most > 0 {
                    length = length.min(inner.at_most);
                }
                let stop = (start + length).min(inner.data.len());
                let bytes = inner.data[start..stop].to_vec();
                Answer::Bytes { bytes: bytes.into(), end: stop == inner.data.len() }
            }
            AskWhat::Write { offset, bytes, flags, values } => {
                failed = inner.fail_at.is_some_and(|at| offset >= at);
                let (bytes, at) = (&bytes.0, offset as usize);
                inner.writes.push((offset, bytes.len(), flags));
                inner.values.push(values);
                if flags & WRITE_DISCARD != 0 {
                    inner.data.clear();
                } else if !failed {
                    if inner.data.len() < at + bytes.len() || flags & WRITE_TRUNCATE != 0 {
                        inner.data.resize(at + bytes.len(), 0);
                    }
                    inner.data[at..at + bytes.len()].copy_from_slice(bytes);
                    inner.committed |= flags & WRITE_FINISH != 0;
                }
                Answer::Done
            }
            _ => Answer::Error("unknown request".into()),
        };
        if inner.silent {
            inner.waiting.push(tx);
        } else {
            let answer = if failed { Answer::Error("broken".into()) } else { answer };
            let _ = tx.send(JobMsg::Answer { answer: Some(answer), done: true });
        }
        (call, rx)
    }

    fn cancel(&self, _call: CallId) {
        self.inner().cancelled += 1;
    }
}
