//! Copying, moving, deleting and trashing on one engine for this computer and servers ([`OpRequest`], [`run`]),
//! with conflicts, progress and the per-drive job queue's rules ([`plan_queue`]); measuring files before they are
//! thrown into the trash ([`measure_discard`]).

mod discard;
mod file_ops;
mod job_queue;

pub use discard::{Measured, TrashRoom, measure as measure_discard, room as discard_room};
pub(crate) use file_ops::scan::totals;
pub use file_ops::{
    Conflict, ConflictHandler, ConflictPlace, ConflictPolicy, ConflictRequest, Decision, FixedDecision, Follower,
    IoFailure, LinkName, Move, NewLink, OpCause, OpContext, OpError, OpKind, OpOutcome, OpRequest, Phase, Progress,
    ProgressSnapshot, Removal, Resolution, Totals, TransferMode, Trash, channel_handler, into_itself, links_job,
    move_as, run,
};
pub use job_queue::{
    DriveKey, JobId, JobKind, QueueEntry, QueueState, Verdict, drive_key, drives as queue_drives, plan as plan_queue,
    small_totals,
};
