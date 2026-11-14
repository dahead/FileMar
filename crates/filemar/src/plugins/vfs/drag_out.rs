//! A plugin's nodes dragged into other programs (API 0.9): fetched first – copied with filemar's file operations
//! into a new folder of this process' temporary folder, as folders and files named by their labels made valid and
//! dated by their times – and dragged out as those copies, which other programs can only copy. The fetching starts
//! with the drag, so that the copies are ready when the pointer leaves the window, and ends with it when the drag
//! ends before they are ready ([`Fetching`]): a drag inside filemar costs only what was read until the drop.

use crate::drop::Prepared;
use filemar_core::control::Control;
use filemar_core::file_ops::{self, FixedDecision, OpContext, OpKind, OpRequest, Progress, Resolution};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The fetching of a drag's nodes; dropped with the drag, it ends a fetching that is not done.
pub struct Fetching(Control);

impl Drop for Fetching {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// Starts fetching `nodes` on a worker: their local copies (or why there are none; empty when the fetching was
/// ended) go into the returned cell.
pub fn fetch(nodes: Vec<PathBuf>) -> (Prepared, Fetching) {
    let (prepared, control): (Prepared, Control) = Default::default();
    let (cell, stop) = (prepared.clone(), control.clone());
    crate::dialogs::spawn_worker("node drag", move || {
        let _ = cell.set(copies(nodes, &stop));
    });
    (prepared, Fetching(control))
}

/// Copies `nodes` into a new folder of the temporary folder: the top-most copies.
fn copies(nodes: Vec<PathBuf>, control: &Control) -> Result<Vec<PathBuf>, String> {
    let dir = filemar_platform::temp::subfolder("drag").map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let outcome = file_ops::run(&request(nodes, &dir), &context(), control, &Progress::default());
    if outcome.cancelled {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(String::new());
    }
    match outcome.errors.first() {
        Some(error) => Err(error.message.clone()),
        None => Ok(outcome.created),
    }
}

fn request(sources: Vec<PathBuf>, target: &Path) -> OpRequest {
    OpRequest { kind: OpKind::Copy, sources, target: Some(target.to_path_buf()) }
}

/// Two nodes of one label both arrive ("name (2)").
fn context() -> OpContext {
    let platform = filemar_platform::current();
    OpContext {
        case: platform.path_case(),
        trash: platform.trash(),
        files: platform.files(),
        conflicts: Arc::new(FixedDecision(Resolution::KeepBoth)),
        nodes: Arc::new(super::transfers::PluginNodes),
        names: platform.name_rules(),
    }
}
