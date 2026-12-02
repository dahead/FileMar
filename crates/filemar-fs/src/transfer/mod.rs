//! Copying, moving, deleting and trashing on one engine for this computer and servers ([`OpRequest`], [`run`]),
//! with conflicts, progress and the per-drive job queue's rules ([`plan_queue`]).

mod file_ops;
mod job_queue;

pub(crate) use file_ops::scan::totals;
pub use file_ops::{
    Conflict, ConflictHandler, ConflictPolicy, ConflictRequest, Decision, FixedDecision, OpContext, OpError, OpKind,
    OpOutcome, OpRequest, Phase, Progress, ProgressSnapshot, Resolution, Trash, channel_handler, into_itself,
    links_job, move_as, run, same_content,
};
pub use job_queue::{
    DriveKey, JobKind, QueueEntry, QueueState, Verdict, drives as queue_drives, plan as plan_queue, small_totals,
};
