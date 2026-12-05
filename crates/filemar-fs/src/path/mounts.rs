//! The mount points of the drives and network locations this computer knows ([`MountPoints`]): which volume a path
//! lies on, found from the path alone, without I/O. The longest mount point a path lies at or below is its volume
//! (`/media/stick` before `/`), so the points are kept longest first.

use super::{LocalPath, PathCase};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MountPoints {
    /// Longest first, each once.
    points: Vec<LocalPath>,
    case: PathCase,
}

impl MountPoints {
    /// The mount points `points` (in any order, repeats allowed), compared under `case`.
    pub fn new(points: impl IntoIterator<Item = LocalPath>, case: PathCase) -> MountPoints {
        let mut points: Vec<LocalPath> = points.into_iter().collect();
        points.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
        let mut unique: Vec<LocalPath> = Vec::with_capacity(points.len());
        for point in points {
            if !unique.iter().any(|u| u.same(&point, case)) {
                unique.push(point);
            }
        }
        MountPoints { points: unique, case }
    }

    /// The volume `path` lies on: the longest mount point it is at or below; `None` on no known volume (an unmapped
    /// share, a volume mounted after these points were read).
    pub fn volume_of(&self, path: &Path) -> Option<&LocalPath> {
        self.points.iter().find(|point| self.case.is_under(path, point))
    }

    /// Whether `a` and `b` lie on one known volume. Paths on no known volume may be on two different ones, so they
    /// never count as one.
    pub fn same_volume(&self, a: &LocalPath, b: &LocalPath) -> bool {
        self.volume_of(a).is_some_and(|v| self.volume_of(b).is_some_and(|w| std::ptr::eq(v, w)))
    }

    /// How the mount points compare.
    pub fn case(&self) -> PathCase {
        self.case
    }
}
