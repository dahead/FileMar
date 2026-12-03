//! What every part of one copy or move reads: the file systems of the current source, the control, the progress
//! and whether it copies or moves.

use super::pair::Pair;
use crate::control::Control;
use crate::transfer::file_ops::op::TransferMode;
use crate::transfer::file_ops::progress::Progress;

#[derive(Clone, Copy)]
pub(super) struct Cx<'a> {
    pub(super) pair: Pair<'a>,
    pub(super) control: &'a Control,
    pub(super) progress: &'a Progress,
    pub(super) mode: TransferMode,
}
