//! Reading a file whose values this version does not all know: a value that cannot be read (a theme of a newer
//! version, a typo) is left out and its field keeps the default, instead of the whole file falling back.

use super::{FieldPath, Segment};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// Removes from `value` what `T` cannot read and returns the paths of the removed values. `value` reads as `T`
/// afterwards; `None` when nothing of it can be read, whatever is removed.
pub(crate) fn prune<T: DeserializeOwned>(value: &mut Value) -> Option<Vec<FieldPath>> {
    let mut dropped = Vec::new();
    let reads = |v: Value| serde_json::from_value::<T>(v).is_ok();
    fix(value, &FieldPath::default(), &reads, &mut dropped).then_some(dropped)
}

/// Makes `node` readable by removing parts of it; `reads` tells whether a replacement for `node` can be read, with
/// nothing else around it that could fail. False: `node` cannot be read whatever is removed.
fn fix(node: &mut Value, path: &FieldPath, reads: &dyn Fn(Value) -> bool, dropped: &mut Vec<FieldPath>) -> bool {
    if reads(node.clone()) {
        return true;
    }
    match node {
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                let Some(child) = map.get_mut(&key) else { continue };
                let alone = |v: Value| reads(Value::Object(Map::from_iter([(key.clone(), v)])));
                let at = path.child(Segment::Key(key.clone()));
                let before = dropped.len();
                if !fix(child, &at, &alone, dropped) {
                    map.remove(&key);
                    dropped.truncate(before);
                    dropped.push(at);
                }
            }
        }
        Value::Array(items) => {
            let mut kept = Vec::with_capacity(items.len());
            for (index, mut item) in std::mem::take(items).into_iter().enumerate() {
                let alone = |v: Value| reads(Value::Array(vec![v]));
                let at = path.child(Segment::Index(index));
                let before = dropped.len();
                if fix(&mut item, &at, &alone, dropped) {
                    kept.push(item);
                } else {
                    dropped.truncate(before);
                    dropped.push(at);
                }
            }
            *items = kept;
        }
        _ => return false,
    }
    reads(node.clone())
}
