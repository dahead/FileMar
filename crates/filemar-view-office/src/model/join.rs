//! Joining two versions of the office that both come from a third one, record by record and field by field: what
//! changed from `base` to `mine` is as in `mine`, everything else as in `theirs`. Joining what another filemar process
//! wrote and undoing one step among later changes are both this.

use filemar_fs::path::PathCase;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

/// One of a list of records, known by a key of its own.
pub(super) trait Record: Clone + PartialEq {
    type Key: Clone + Eq + Hash;

    fn key(&self, case: PathCase) -> Self::Key;

    /// The three versions of one record joined.
    fn joined(base: &Self, mine: &Self, theirs: &Self, case: PathCase) -> Self;
}

/// Records are shared between the versions of the office that hold them unchanged.
impl<T: Record> Record for Arc<T> {
    type Key = T::Key;

    fn key(&self, case: PathCase) -> T::Key {
        T::key(self, case)
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, case: PathCase) -> Self {
        Arc::new(T::joined(base, mine, theirs, case))
    }
}

/// A value that is joined as a whole.
pub(super) fn value<T: Clone + PartialEq>(base: &T, mine: &T, theirs: &T) -> T {
    if mine == base { theirs.clone() } else { mine.clone() }
}

/// Joins lists of records. A record added or taken away on either side is so in the result; one that was changed in
/// `mine` stays where `theirs` took it away, and one taken away in `mine` goes even where `theirs` changed it. The
/// order is that of `mine` where it changed, else that of `theirs`; a record the other list adds stands behind the one
/// it follows there.
pub(super) fn records<T: Record>(base: &[T], mine: &[T], theirs: &[T], case: PathCase) -> Vec<T> {
    if mine == base {
        return theirs.to_vec();
    }
    if theirs == base {
        return mine.to_vec();
    }
    let by_key = |list: &[T]| -> HashMap<T::Key, T> { list.iter().map(|r| (r.key(case), r.clone())).collect() };
    let (in_base, in_mine, in_theirs) = (by_key(base), by_key(mine), by_key(theirs));
    let joined = |key: &T::Key| -> Option<T> {
        match (in_base.get(key), in_mine.get(key), in_theirs.get(key)) {
            (Some(base), Some(mine), Some(theirs)) => Some(if mine == base {
                theirs.clone()
            } else if theirs == base {
                mine.clone()
            } else {
                T::joined(base, mine, theirs, case)
            }),
            (Some(base), Some(mine), None) => (mine != base).then(|| mine.clone()),
            (Some(_), None, _) => None,
            (None, Some(mine), _) => Some(mine.clone()),
            (None, None, theirs) => theirs.cloned(),
        }
    };
    let shared_order = |list: &[T], other: &HashMap<T::Key, T>| -> Vec<T::Key> {
        list.iter().map(|r| r.key(case)).filter(|key| other.contains_key(key)).collect()
    };
    let reordered = shared_order(mine, &in_base) != shared_order(base, &in_mine);
    let (lead, other) = if reordered { (mine, theirs) } else { (theirs, mine) };

    let leading: HashSet<T::Key> = lead.iter().map(|r| r.key(case)).collect();
    let mut first: Vec<T> = Vec::new();
    let mut behind: HashMap<T::Key, Vec<T>> = HashMap::new();
    let mut before: Option<T::Key> = None;
    for key in other.iter().map(|r| r.key(case)) {
        if leading.contains(&key) {
            before = Some(key);
        } else if let Some(record) = joined(&key) {
            match &before {
                Some(before) => behind.entry(before.clone()).or_default().push(record),
                None => first.push(record),
            }
        }
    }
    let mut out = first;
    for key in lead.iter().map(|r| r.key(case)) {
        out.extend(joined(&key));
        out.extend(behind.remove(&key).unwrap_or_default());
    }
    out
}
