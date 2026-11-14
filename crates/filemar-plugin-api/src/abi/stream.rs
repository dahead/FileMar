//! Contents of entries (API 0.9): streams. filemar asks the plugin of a virtual file system for one entry's
//! metadata ([`PROVIDE_STAT`]) and reads ([`PROVIDE_READ`]) and writes ([`PROVIDE_WRITE`]) its contents in chunks
//! at offsets. Each is a request to the folder ([`super::PROVIDER_FOLDER`]) with the entry's address in
//! [`super::FmProvideRequest::path`] and its chain in `segments`, and each is a job: the plugin answers at once or
//! [`super::DATA_PENDING`] and later [`super::FmHostApi::job_answer`], reports progress and hears
//! [`super::EVENT_JOB_CANCELLED`]. The calls are the same whatever carries the bytes between filemar and the
//! plugin.
//!
//! What filemar may ask of the entries of a level is in the level's profile ([`super::FmProfile::capabilities`]):
//! [`CAN_READ`], [`CAN_WRITE`], [`CAN_SEEK`]. Any plugin reads a file – real or of any plugin's virtual file
//! system – with [`super::FmHostApi::read`].

use std::ffi::c_void;

/// [`super::FmProvideRequest::reason`]: the metadata of the entry `segments` without listing its level. The
/// plugin answers [`super::DATA_ENTRIES`] with that one entry (its `chain` empty), or [`super::DATA_ERROR`] (e.g.
/// there is no such entry).
pub const PROVIDE_STAT: u32 = 6;
/// Up to `length` bytes of the entry `segments` from `offset`. The plugin answers [`DATA_BYTES`] – fewer bytes
/// than asked are fine, filemar asks for the rest; [`BYTES_END`] or no bytes: the entry ends there – or
/// [`super::DATA_ERROR`]. `length` is at most [`STREAM_CHUNK_MAX`]. Without [`CAN_SEEK`] the reads of an entry come
/// in order: the first at 0, each next where the last answer ended.
pub const PROVIDE_READ: u32 = 7;
/// Writes `bytes` (at most [`STREAM_CHUNK_MAX`]) into the entry `segments` at `offset`, as `flags` say (`WRITE_*`).
/// The plugin answers [`super::DATA_SAVED`] once it took all of them, or [`super::DATA_ERROR`]. The writes of an
/// entry come in order, one after the other's answer, the first with [`WRITE_TRUNCATE`] unless filemar continues
/// an entry ([`CAN_SEEK`]); the last has [`WRITE_FINISH`], or [`WRITE_DISCARD`] follows.
pub const PROVIDE_WRITE: u32 = 8;

/// [`super::FmProvided::kind`]: bytes of an entry ([`PROVIDE_READ`]): `bytes`, `byte_count` and `flags`
/// ([`BYTES_END`]).
pub const DATA_BYTES: u32 = 13;

/// [`super::FmProvided::flags`] of [`DATA_BYTES`]: the entry ends with these bytes.
pub const BYTES_END: u32 = 1 << 0;

/// [`super::FmProvideRequest::flags`] of [`PROVIDE_WRITE`]: the entry may be missing: create it. Without it a
/// missing entry is an error.
pub const WRITE_CREATE: u32 = 1 << 0;
/// What the entry held before goes: after this write it ends where the written bytes end.
pub const WRITE_TRUNCATE: u32 = 1 << 1;
/// The last write of the entry: the plugin commits what was written (an upload ends, a transaction closes).
pub const WRITE_FINISH: u32 = 1 << 2;
/// filemar gives the entry up (the user cancelled, an error): the request has no bytes, and the plugin drops what
/// was written since the first write – an entry created by it is gone, one that existed is as it was where the
/// plugin can do that.
pub const WRITE_DISCARD: u32 = 1 << 3;
/// All write flags this API version knows.
pub const WRITE_ALL: u32 = WRITE_CREATE | WRITE_TRUNCATE | WRITE_FINISH | WRITE_DISCARD;

/// [`super::FmProfile::capabilities`]: the contents of the level's file entries can be read ([`PROVIDE_STAT`],
/// [`PROVIDE_READ`]).
pub const CAN_READ: u32 = 1 << 0;
/// Entries of the level can be written and created by writing ([`PROVIDE_STAT`], [`PROVIDE_WRITE`]).
pub const CAN_WRITE: u32 = 1 << 1;
/// Reads and writes may start at any offset. Without it filemar reads and writes an entry only from its start to
/// its end.
pub const CAN_SEEK: u32 = 1 << 2;
/// All capabilities this API version knows.
pub const CAN_ALL: u32 = CAN_READ | CAN_WRITE | CAN_SEEK;

/// Most bytes of one read's answer and of one write.
pub const STREAM_CHUNK_MAX: usize = 16 << 20;

/// [`super::FmHostApi::read`]: receives the bytes, borrowed for the call; `end`: 1 when the file ends with them.
pub type FmBytesSink = unsafe extern "C" fn(user: *mut c_void, bytes: *const u8, count: usize, end: u32);
