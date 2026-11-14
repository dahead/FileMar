//! [`Host`]'s answers to requests about nodes (API 0.9, [`crate::abi::request`]): one function per kind of
//! answer, the progress of a job, reading any file and the heartbeat. All callable from any thread.
//!
//! An answer function fails with [`crate::abi::FmStatus::NOT_FOUND`] once its job ended or was cancelled, and with
//! [`crate::abi::FmStatus::INVALID_ARGUMENT`] when the job's request takes another kind of answer.

use super::{Error, Host, check};
use crate::abi::FmStr;
use crate::node::AbiNodes;
use crate::{Address, Bytes, Description, Node};
use std::ffi::c_void;

impl Host {
    /// Children for the job of a [`crate::ChildrenRequest`], in any number of batches (`done`: nothing follows);
    /// or the one node of a [`crate::StatRequest`], with `done`.
    pub fn answer_nodes(&self, job: u64, nodes: &[Node], done: bool) -> Result<(), Error> {
        let raw = AbiNodes::new(nodes);
        // SAFETY: valid table; the nodes and what they point to live for the call.
        check(unsafe { (self.api.answer_nodes)(self.api.host, job, raw.as_ptr(), raw.len(), u32::from(done)) })
    }

    /// A message instead of children for the job of a [`crate::ChildrenRequest`] (e.g. "Not connected"), with the
    /// id of one of the plugin's commands as a button below it (empty: none). Ends the job.
    pub fn answer_message(&self, job: u64, text: &str, command: &str) -> Result<(), Error> {
        // SAFETY: valid table; the strings live for the call.
        check(unsafe { (self.api.answer_message)(self.api.host, job, FmStr::new(text), FmStr::new(command)) })
    }

    /// What a node says about itself, for the job of a [`crate::DescribeRequest`].
    pub fn answer_description(&self, job: u64, description: &Description) -> Result<(), Error> {
        // SAFETY: valid table; the description and what it points to live for the call.
        check(description.with_abi(|raw| unsafe { (self.api.answer_description)(self.api.host, job, raw) }))
    }

    /// The node a typed address names, for the job of a [`crate::ResolveRequest`].
    pub fn answer_address(&self, job: u64, address: &Address) -> Result<(), Error> {
        // SAFETY: valid table; the address and what it points to live for the call.
        check(address.with_abi(|raw| unsafe { (self.api.answer_address)(self.api.host, job, raw) }))
    }

    /// Bytes of what a node holds, for the job of a [`crate::ReadRequest`].
    pub fn answer_bytes(&self, job: u64, bytes: &Bytes) -> Result<(), Error> {
        let (ptr, count) = (bytes.bytes.as_ptr(), bytes.bytes.len());
        // SAFETY: valid table; the bytes live for the call.
        check(unsafe { (self.api.answer_bytes)(self.api.host, job, ptr, count, u32::from(bytes.end)) })
    }

    /// The bytes of a [`crate::WriteRequest`] were taken, all of them.
    pub fn answer_done(&self, job: u64) -> Result<(), Error> {
        // SAFETY: valid table.
        check(unsafe { (self.api.answer_done)(self.api.host, job) })
    }

    /// The request of `job` failed: why, in filemar's language – filemar shows it to the user. Ends every job.
    pub fn answer_error(&self, job: u64, text: &str) -> Result<(), Error> {
        // SAFETY: valid table; the string lives for the call.
        check(unsafe { (self.api.answer_error)(self.api.host, job, FmStr::new(text)) })
    }

    /// How far the open job `job` is: `fraction` 0..=1 (`None`: unknown), `done` of `total` units of the job's
    /// own (0: not counted) and the item it works on. As often as you like.
    pub fn job_progress(
        &self,
        job: u64,
        fraction: Option<f64>,
        done: u64,
        total: u64,
        item: &str,
    ) -> Result<(), Error> {
        // SAFETY: valid table; `item` lives for the call.
        check(unsafe {
            (self.api.job_progress)(self.api.host, job, fraction.unwrap_or(-1.0), done, total, FmStr::new(item))
        })
    }

    /// Up to `length` bytes (at most [`crate::abi::STREAM_CHUNK_MAX`]) from `offset` of the file `path`: a real
    /// file's full path, or the path of a node of any plugin (filemar asks its plugin). Fewer bytes than asked
    /// without the end: ask for the rest. Blocks until the bytes are there, however long the node's plugin
    /// takes: call it from a thread of your own unless the file is a real one. One of the plugin's own nodes read
    /// on the thread of its calls is [`crate::abi::FmStatus::DEADLOCK`] – that thread would have to answer.
    pub fn read(&self, path: &str, offset: u64, length: u64) -> Result<Bytes, Error> {
        self.read_for(0, path, offset, length)
    }

    /// [`Host::read`] for the job `job` of this plugin: once filemar cancels the job, the read ends with
    /// [`crate::abi::FmStatus::CANCELLED`].
    pub fn read_for(&self, job: u64, path: &str, offset: u64, length: u64) -> Result<Bytes, Error> {
        let mut out = Bytes::default();
        // SAFETY: valid table; `out` outlives the call and is what `bytes_sink` writes to.
        check(unsafe {
            (self.api.read)(self.api.host, job, FmStr::new(path), offset, length, (&raw mut out).cast(), bytes_sink)
        })?;
        Ok(out)
    }

    /// Tells filemar that the plugin is alive. While one of the plugin's calls runs, filemar asks once a second;
    /// every call of the host answers, so only a call that works for long without one needs this (about once a
    /// second, from the thread of the call). A plugin that does not answer several times in a row is shown to
    /// the user, who waits or turns it off.
    pub fn beat(&self) {
        // SAFETY: valid table.
        unsafe { (self.api.beat)(self.api.host) };
    }
}

/// Copies the bytes into `*user` (a [`Bytes`]).
unsafe extern "C" fn bytes_sink(user: *mut c_void, bytes: *const u8, count: usize, end: u32) {
    // SAFETY: `user` is the caller's `Bytes`; `count` bytes are readable for the call.
    unsafe {
        let out = &mut *user.cast::<Bytes>();
        if !bytes.is_null() {
            out.bytes.extend_from_slice(std::slice::from_raw_parts(bytes, count));
        }
        out.end = end != 0;
    }
}
