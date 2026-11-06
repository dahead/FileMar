//! File drags of one window, wherever they come from: started in the file list (an egui drag payload) or coming
//! from outside (the platform's drop target). The window publishes the drag of the frame with [`begin_frame`];
//! every drop target (folder items, the list background, tabs, sidebar entries, breadcrumbs) asks [`offer`]
//! whether the pointer is over it and gets the effect a drop there would have; the last target asked wins (it is
//! drawn on top). The window reads the result with [`take_target`] at the end of the frame.
//!
//! Effect rules (Explorer): nothing into one of the dragged folders, nothing into the folder the items come from
//! (except a copy with Ctrl); Ctrl copies, Shift moves; otherwise items move within one drive and are copied to
//! another one.

use egui::{Context, Id, Pos2};
use filemar_core::paths::PathCase;
use filemar_platform::dnd::{DragKeys, DropEffect};
use filemar_platform::{Location, LocationGroup};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Payload of a drag started in a file list.
pub struct FileDrag {
    pub paths: Arc<[PathBuf]>,
    /// Items inside a ZIP file: their extracted copies, filled by a worker started with the drag.
    pub prepared: Option<Prepared>,
}

/// Real files for items that only exist inside an archive (extracted to a temporary folder), or the error.
pub type Prepared = Arc<std::sync::OnceLock<Result<Vec<PathBuf>, String>>>;

/// The drag of this frame.
#[derive(Clone)]
pub struct Drag {
    pub paths: Arc<[PathBuf]>,
    /// Pointer position (window coordinates, points).
    pub pos: Pos2,
    pub keys: DragKeys,
    /// Started in this window (otherwise it comes from outside).
    pub internal: bool,
    /// Items from a ZIP file (see [`FileDrag::prepared`]): they can only be copied.
    pub prepared: Option<Prepared>,
    /// Mount points of the drives, longest first, for the move-or-copy rule.
    volumes: Arc<Vec<PathBuf>>,
    case: PathCase,
}

/// Where a drop would go and what it would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub folder: PathBuf,
    pub effect: DropEffect,
}

fn drag_id() -> Id {
    Id::unique("filemar_file_drag")
}

fn target_id() -> Id {
    Id::unique("filemar_drop_target")
}

/// Mount points of drives and network locations, longest first, so the first prefix match is the volume.
pub fn volumes(locations: &[Location]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = locations
        .iter()
        .filter(|l| matches!(l.group, LocationGroup::Drives | LocationGroup::Network))
        .map(|l| l.path.clone())
        .collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
    v
}

impl Drag {
    pub fn new(
        paths: Arc<[PathBuf]>,
        pos: Pos2,
        keys: DragKeys,
        internal: bool,
        volumes: Arc<Vec<PathBuf>>,
        case: PathCase,
    ) -> Self {
        Self { paths, pos, keys, internal, prepared: None, volumes, case }
    }

    pub fn with_prepared(mut self, prepared: Option<Prepared>) -> Self {
        self.prepared = prepared;
        self
    }

    /// The effect of dropping into `folder`.
    pub fn effect_into(&self, folder: &Path) -> DropEffect {
        let Some(first) = self.paths.first() else { return DropEffect::None };
        let case = self.case;
        let same_folder = first.parent().is_some_and(|p| case.path_key(p) == case.path_key(folder));
        if self.paths.iter().any(|p| case.is_under(folder, p)) {
            return DropEffect::None;
        }
        if self.prepared.is_some() {
            // Items of an archive are copied out; the archive itself stays as it is.
            return if same_folder { DropEffect::None } else { DropEffect::Copy };
        }
        if same_folder {
            // Ctrl duplicates in place ("name - Copy"); anything else would do nothing.
            return if self.keys.ctrl { DropEffect::Copy } else { DropEffect::None };
        }
        match (self.keys.ctrl, self.keys.shift) {
            (true, _) => DropEffect::Copy,
            (false, true) => DropEffect::Move,
            (false, false) if self.volume(first) == self.volume(folder) => DropEffect::Move,
            (false, false) => DropEffect::Copy,
        }
    }

    fn volume(&self, path: &Path) -> Option<usize> {
        self.volumes.iter().position(|v| self.case.is_under(path, v))
    }
}

/// Publishes the drag of this frame (or none) and clears the target of the last frame.
pub fn begin_frame(ctx: &Context, drag: Option<Drag>) {
    ctx.data_mut(|d| {
        match drag {
            Some(drag) => {
                d.insert_temp(drag_id(), Arc::new(drag));
            }
            None => d.remove::<Arc<Drag>>(drag_id()),
        }
        d.remove::<Target>(target_id());
    });
}

/// The drag of this frame.
pub fn current(ctx: &Context) -> Option<Arc<Drag>> {
    ctx.data(|d| d.get_temp::<Arc<Drag>>(drag_id()))
}

/// A drop target at `rect` for `folder`: if the drag is over it, it becomes the frame's target and the effect is
/// returned (also [`DropEffect::None`]: the target is there but refuses, e.g. the items' own folder).
pub fn offer(ctx: &Context, rect: egui::Rect, folder: &Path) -> Option<DropEffect> {
    let drag = current(ctx)?;
    if !rect.contains(drag.pos) {
        return None;
    }
    let effect = drag.effect_into(folder);
    set_target(ctx, Target { folder: folder.to_path_buf(), effect });
    Some(effect)
}

/// Like [`offer`] when the caller already knows the pointer is over the target.
pub fn offer_here(ctx: &Context, folder: &Path) -> Option<DropEffect> {
    let drag = current(ctx)?;
    let effect = drag.effect_into(folder);
    set_target(ctx, Target { folder: folder.to_path_buf(), effect });
    Some(effect)
}

/// Marks that the pointer is over something that takes no files (it hides a target found earlier).
pub fn refuse(ctx: &Context) {
    set_target(ctx, Target { folder: PathBuf::new(), effect: DropEffect::None });
}

fn set_target(ctx: &Context, target: Target) {
    ctx.data_mut(|d| {
        d.insert_temp(target_id(), target);
    });
}

/// The target found in this frame.
pub fn take_target(ctx: &Context) -> Option<Target> {
    ctx.data_mut(|d| {
        let target = d.get_temp::<Target>(target_id());
        d.remove::<Target>(target_id());
        target
    })
}

/// Text for the drag badge: "Move to Documents" / "Copy to Documents".
pub fn effect_label(effect: DropEffect, folder: &Path) -> Option<String> {
    let name = folder.file_name().map_or_else(|| folder.to_string_lossy(), |n| n.to_string_lossy());
    match effect {
        DropEffect::Copy => Some(filemar_core::tf!("Copy to {}", name)),
        DropEffect::Move => Some(filemar_core::tf!("Move to {}", name)),
        DropEffect::None | DropEffect::Link => None,
    }
}
