//! Joining what two processes wrote to one file: each top-level key is one value, taken from this process where it
//! changed the key since it last saw the file, else from the file as it is now.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// `mine` with the keys it did not change since `base` (what the file held when this process last saw it) taken from
/// `theirs` (what the file holds now). A key is compared as a whole, a list as one value. `None` when one of them is
/// no record of keys or the result does not read as `T`.
pub(crate) fn by_keys<T: Serialize + DeserializeOwned>(base: &T, mine: &T, theirs: &T) -> Option<T> {
    let (Value::Object(base), Value::Object(mine), Value::Object(mut joined)) =
        (serde_json::to_value(base).ok()?, serde_json::to_value(mine).ok()?, serde_json::to_value(theirs).ok()?)
    else {
        return None;
    };
    for key in base.keys().chain(mine.keys()) {
        match (base.get(key), mine.get(key)) {
            (before, now) if before == now => {}
            (_, Some(now)) => {
                joined.insert(key.clone(), now.clone());
            }
            (_, None) => {
                joined.remove(key);
            }
        }
    }
    serde_json::from_value(Value::Object(joined)).ok()
}
