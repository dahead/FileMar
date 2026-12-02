//! Reading a file whose values this version does not all know: a value that cannot be read (a theme of a newer
//! version, a typo) is left out and its field keeps the default, instead of the whole file falling back.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// Removes from `value` what `T` cannot read and returns the paths of the removed values ("theme",
/// "saved_views./data", "custom_commands[2]"). `value` reads as `T` afterwards unless everything had to go.
pub(crate) fn prune<T: DeserializeOwned>(value: &mut Value) -> Vec<String> {
    let mut dropped = Vec::new();
    let reads = |v: Value| serde_json::from_value::<T>(v).is_ok();
    if !fix(value, "", &reads, &mut dropped) {
        *value = Value::Object(Map::new());
        dropped = vec![String::new()];
    }
    dropped
}

/// Makes `node` readable by removing parts of it; `reads` tells whether a replacement for `node` can be read, with
/// nothing else around it that could fail. False: `node` cannot be read whatever is removed.
fn fix(node: &mut Value, path: &str, reads: &dyn Fn(Value) -> bool, dropped: &mut Vec<String>) -> bool {
    if reads(node.clone()) {
        return true;
    }
    match node {
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                let Some(child) = map.get_mut(&key) else { continue };
                let alone = |v: Value| reads(Value::Object(Map::from_iter([(key.clone(), v)])));
                let at = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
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
                let at = format!("{path}[{index}]");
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
