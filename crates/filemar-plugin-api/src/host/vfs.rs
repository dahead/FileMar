//! [`Host`]'s virtual file systems (API 0.9, [`crate::abi::vfs`]): naming levels and entries, profiles, answers
//! and progress of jobs, changed entries and descriptions, and the levels filemar holds.

use super::{Error, Host, check, string_sink, strs};
use crate::abi::{self, FmAddress, FmProfile, FmStatus, FmStr, FmStrList};
use crate::{Address, Entry, LevelInfo, Profile, Provided};
use std::ffi::c_void;

impl Host {
    /// The path of the chain `segments` of the plugin's virtual folder `folder` (its id; the folder needs a
    /// scheme): a level, or the address of an entry (its level's segments, its chain and its id). Every call that
    /// takes a path takes it. Never parse it: [`Host::address`] reads it.
    pub fn entries_path(&self, folder: &str, segments: &[&str]) -> Result<String, Error> {
        let list = strs(segments);
        let mut out: Option<String> = None;
        // SAFETY: valid table; `list` and the strings live for the call; `out` is what `string_sink` writes to.
        let status = unsafe {
            (self.api.entries_path)(
                self.api.host,
                FmStr::new(folder),
                FmStrList::new(&list),
                (&raw mut out).cast(),
                string_sink,
            )
        };
        check(status)?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// What `path` – a level or an entry, as selections, invocations and events name them – stands for; `None`
    /// when it is no path of the plugin's virtual file systems (e.g. a real file). Does not block.
    pub fn address(&self, path: &str) -> Option<Address> {
        let mut out: Option<Address> = None;
        // SAFETY: valid table; `out` outlives the call and is what `address_sink` writes to.
        let status =
            unsafe { (self.api.entries_address)(self.api.host, FmStr::new(path), (&raw mut out).cast(), address_sink) };
        out.filter(|_| status == FmStatus::OK)
    }

    /// Registers a profile – what the levels naming it offer –, replacing one of the same id. Callable from any
    /// thread at any time.
    pub fn register_profile(&self, profile: &Profile<'_>) -> Result<(), Error> {
        let columns = strs(profile.columns);
        let raw = FmProfile {
            size: size_of::<FmProfile>(),
            id: FmStr::new(profile.id),
            columns: FmStrList::new(&columns),
            sort: FmStr::new(profile.sort),
            sort_order: if profile.descending { abi::SORT_DESCENDING } else { abi::SORT_ASCENDING },
            group_by: FmStr::new(profile.group_by),
            view: profile.view.map_or(abi::VIEW_DEFAULT, |v| v as u32),
            capabilities: [
                (profile.can_read, abi::CAN_READ),
                (profile.can_write, abi::CAN_WRITE),
                (profile.can_seek, abi::CAN_SEEK),
            ]
            .iter()
            .fold(0, |all, &(on, flag)| if on { all | flag } else { all }),
        };
        // SAFETY: valid table; `raw`, `columns` and the strings live for the call.
        check(unsafe { (self.api.register_profile)(self.api.host, &raw) })
    }

    /// An answer to the job `job` whose request answered [`Provided::Pending`]; `done`: nothing follows. Entries
    /// come in any number of [`Provided::Entries`] batches; a description ([`Provided::Level`]) and an address
    /// ([`Provided::Path`]) are one answer with `done`; [`Provided::Message`] and [`Provided::Error`] end every
    /// job. Callable from any thread. [`FmStatus::NOT_FOUND`]: the job ended or was cancelled.
    pub fn job_answer(&self, job: u64, answer: &Provided, done: bool) -> Result<(), Error> {
        let status = crate::provide::with_raw(answer, |raw| {
            // SAFETY: valid table; `raw` and what it points to live for the call.
            unsafe { (self.api.job_answer)(self.api.host, job, raw, u32::from(done)) }
        });
        check(status.unwrap_or(FmStatus::INVALID_ARGUMENT))
    }

    /// How far the pending job `job` is: `fraction` 0..=1 (`None`: unknown), `done` of `total` units of the job's
    /// own (0: not counted) and the item it works on. Callable from any thread, as often as you like.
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

    /// The description of the level `path` ([`Host::entries_path`]) changed: lists showing it, tabs and the
    /// address bar follow. Replaces the whole description. Callable from any thread.
    pub fn level_changed(&self, path: &str, level: &LevelInfo) -> Result<(), Error> {
        let raw = crate::vfs::raw_level(level);
        // SAFETY: valid table; `raw` and what it points to live for the call.
        check(unsafe { (self.api.level_changed)(self.api.host, FmStr::new(path), &raw const raw.level) })
    }

    /// Entries of the level `path` ([`Host::entries_path`]) were added, changed (matched by chain and id) or
    /// removed (`removed`: their addresses):
    /// lists showing it and levels filemar caches change in place. Callable from any thread.
    pub fn entries_changed(
        &self,
        path: &str,
        added: &[Entry],
        changed: &[Entry],
        removed: &[&str],
    ) -> Result<(), Error> {
        let (added, changed, removed) =
            (crate::vfs::raw_entries(added), crate::vfs::raw_entries(changed), strs(removed));
        // SAFETY: valid table; the entries, their strings and `removed` live for the call.
        check(unsafe {
            (self.api.entries_changed)(
                self.api.host,
                FmStr::new(path),
                added.entries.as_ptr(),
                added.entries.len(),
                changed.entries.as_ptr(),
                changed.entries.len(),
                FmStrList::new(&removed),
            )
        })
    }

    /// The paths of every level of the plugin's virtual folders that a list shows or filemar caches. Blocks until
    /// filemar answered.
    pub fn held_folders(&self) -> Result<Vec<String>, Error> {
        let mut out: Vec<String> = Vec::new();
        // SAFETY: valid table; `out` outlives the call and is what `list_sink` writes to.
        check(unsafe { (self.api.get_held_folders)(self.api.host, (&raw mut out).cast(), list_sink) })?;
        Ok(out)
    }
}

impl Host {
    /// Up to `length` bytes (at most [`abi::STREAM_CHUNK_MAX`]) from `offset` of the file `path`: a real file's
    /// full path, or the address of an entry of any plugin's virtual file system (filemar asks its plugin).
    /// Returns the bytes and whether the file ends with them; fewer bytes than asked without the end: ask for the
    /// rest. Blocks until the bytes are there, however long the entry's plugin takes: call it from a thread of
    /// your own unless the file is a real one. One of the plugin's own entries read on the thread of its calls is
    /// [`FmStatus::DEADLOCK`] – that thread would have to answer.
    pub fn read(&self, path: &str, offset: u64, length: u64) -> Result<(Vec<u8>, bool), Error> {
        self.read_for(0, path, offset, length)
    }

    /// [`Host::read`] for the job `job` of this plugin (a provider asked about an entry): once filemar cancels
    /// the job, the read ends with [`FmStatus::CANCELLED`].
    pub fn read_for(&self, job: u64, path: &str, offset: u64, length: u64) -> Result<(Vec<u8>, bool), Error> {
        let mut out: (Vec<u8>, bool) = (Vec::new(), false);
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

/// Copies the bytes into `*user` (a `(Vec<u8>, bool)`).
unsafe extern "C" fn bytes_sink(user: *mut c_void, bytes: *const u8, count: usize, end: u32) {
    // SAFETY: `user` is the caller's pair; `count` bytes are readable for the call.
    unsafe {
        let out = &mut *user.cast::<(Vec<u8>, bool)>();
        if !bytes.is_null() {
            out.0.extend_from_slice(std::slice::from_raw_parts(bytes, count));
        }
        out.1 = end != 0;
    }
}

/// Copies the paths into `*user` (a `Vec<String>`).
unsafe extern "C" fn list_sink(user: *mut c_void, paths: FmStrList) {
    // SAFETY: `user` is the caller's `Vec<String>`; the list is borrowed for the call.
    unsafe {
        let out = &mut *user.cast::<Vec<String>>();
        out.extend(paths.as_slice().iter().map(|p| p.as_str().unwrap_or_default().to_owned()));
    }
}

/// Copies the address into `*user` (an `Option<Address>`).
unsafe extern "C" fn address_sink(user: *mut c_void, address: *const FmAddress) {
    // SAFETY: `user` is the caller's `Option<Address>`; the address is valid and borrowed for the call.
    unsafe {
        let Some(a) = address.as_ref().filter(|a| a.size >= size_of::<FmAddress>()) else { return };
        let text = |s: &FmStr| s.as_str().unwrap_or_default().to_owned();
        *user.cast::<Option<Address>>() =
            Some(Address { folder: text(&a.folder), segments: a.segments.as_slice().iter().map(text).collect() });
    }
}
