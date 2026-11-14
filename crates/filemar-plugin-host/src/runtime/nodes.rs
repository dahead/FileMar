//! Copying nodes and descriptions (API 0.9) out of the plugin's memory: nodes into the compact [`NodeList`],
//! checked against the ABI's limits and the plugin's node types.

use crate::protocol::{Description, IS_CONTAINER, NodeList, NodeParts, Value};
use filemar_plugin_api::abi::{
    self, CHAIN_MAX, FmDescription, FmNode, FmStr, FmStrList, NODE_ALL, NODES_MAX, PROFILE_FIELDS_MAX, VALUE_NONE,
    VALUE_NUMBER, VALUE_TEXT,
};

/// # Safety
/// `s` must be valid for the call.
unsafe fn text<'a>(s: FmStr) -> Result<&'a str, String> {
    // SAFETY: forwarded; the borrow is used only while the plugin's answer lives (callers copy at once).
    unsafe { s.as_str() }.map_err(|_| "text is not UTF-8".to_owned())
}

/// # Safety
/// `list` must be valid for the call.
pub(crate) unsafe fn texts(list: FmStrList, max: usize) -> Result<Vec<String>, String> {
    if list.len > max {
        return Err(format!("more than {max} texts in a list"));
    }
    // SAFETY: forwarded.
    unsafe { list.as_slice().iter().map(|&s| text(s).map(str::to_owned)).collect() }
}

/// Copies `count` nodes. `container` says whether the plugin's node type of an id is a container (`None`: no such
/// type); it is asked once per run of nodes of one type.
///
/// # Safety
/// `ptr` must be null or point to `count` nodes readable for the call, everything they point to as well.
pub(crate) unsafe fn copy_nodes(
    ptr: *const FmNode,
    count: usize,
    container: &dyn Fn(&str) -> Option<bool>,
) -> Result<NodeList, String> {
    if count > NODES_MAX || (count > 0 && ptr.is_null()) {
        return Err(format!("more than {NODES_MAX} nodes or none given"));
    }
    // SAFETY: forwarded.
    let raw = unsafe { abi::elements(ptr, count) }.ok_or("malformed nodes")?;
    let mut list = NodeList::default();
    list.nodes.reserve(count);
    // The type of the node before, and whether it is a container.
    let mut last: Option<(&str, bool)> = None;
    for n in raw {
        // SAFETY: forwarded.
        let (id, node_type, chain) = unsafe { (text(n.id)?, text(n.node_type)?, n.chain.as_slice()) };
        if n.flags & !NODE_ALL != 0 || n.value_count > PROFILE_FIELDS_MAX || chain.len() > CHAIN_MAX {
            let (values, chain) = (n.value_count, chain.len());
            return Err(format!("node {id:?}: flags {:#x}, {values} values, a chain of {chain} ids", n.flags));
        }
        let is_container = match last {
            Some((known, is_container)) if known == node_type => is_container,
            _ => container(node_type).ok_or_else(|| format!("node {id:?} of the unknown node type {node_type:?}"))?,
        };
        last = Some((node_type, is_container));
        // SAFETY: forwarded.
        let values = unsafe { abi::elements(n.values, n.value_count) }.ok_or("malformed values")?;
        let values = values
            .map(|v| match v.kind {
                VALUE_NONE => Ok(Value::None),
                // SAFETY: forwarded.
                VALUE_TEXT => unsafe { text(v.text) }.map(Value::Text),
                VALUE_NUMBER => Ok(Value::Number(v.number)),
                other => Err(format!("node {id:?}: a value of the unknown kind {other}")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        // SAFETY: forwarded.
        let chain = chain.iter().map(|&c| unsafe { text(c) }).collect::<Result<Vec<_>, _>>()?;
        let flags = n.flags as u8 | if is_container { IS_CONTAINER } else { 0 };
        // SAFETY: forwarded.
        let parts = NodeParts { id, label: unsafe { text(n.label)? }, node_type, flags, real_is_id: false };
        list.push_deep(parts, values, chain.into_iter());
    }
    Ok(list)
}

/// Copies what a container says about itself; a null pointer is the description with every field at its default.
///
/// # Safety
/// `ptr` must be null or point to a description readable for the call, everything it points to as well.
pub(crate) unsafe fn copy_description(ptr: *const FmDescription) -> Result<Description, String> {
    if ptr.is_null() {
        return Ok(Description::default());
    }
    // SAFETY: forwarded; `read_struct` checks the size.
    let d = unsafe { abi::read_struct(ptr) }.ok_or("malformed description")?;
    // SAFETY: forwarded.
    unsafe {
        let profile = text(d.profile)?;
        if !profile.is_empty() && !crate::valid_id(profile) {
            return Err(format!("malformed profile id {profile:?}"));
        }
        Ok(Description {
            title: text(d.title)?.to_owned(),
            address: text(d.address)?.to_owned(),
            status: text(d.status)?.to_owned(),
            profile: profile.to_owned(),
            selected: texts(d.selected, NODES_MAX)?,
        })
    }
}

/// `values` as the ABI's structs; their texts are borrowed from `values`.
pub(crate) fn raw_values(values: &[crate::protocol::OwnedValue]) -> Vec<abi::FmValue> {
    use crate::protocol::OwnedValue;
    let raw = |value: &OwnedValue| {
        let (kind, number, text) = match value {
            OwnedValue::None => (VALUE_NONE, 0, FmStr::EMPTY),
            OwnedValue::Text(text) => (VALUE_TEXT, 0, FmStr::new(text)),
            OwnedValue::Number(number) => (VALUE_NUMBER, *number, FmStr::EMPTY),
        };
        abi::FmValue { size: size_of::<abi::FmValue>(), kind, number, text }
    };
    values.iter().map(raw).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::abi::FmValue;

    fn types(id: &str) -> Option<bool> {
        match id {
            "table" => Some(true),
            "row" => Some(false),
            _ => None,
        }
    }

    #[test]
    fn nodes_are_copied_with_their_values_and_chain_and_bad_ones_refused() {
        let value = |kind, number, text| FmValue { size: size_of::<FmValue>(), kind, number, text };
        let values = [
            value(VALUE_TEXT, 0, FmStr::new("c")),
            value(VALUE_NONE, 0, FmStr::EMPTY),
            value(VALUE_NUMBER, 7, FmStr::EMPTY),
        ];
        let chain = [FmStr::new("deep"), FmStr::new("")];
        let node = FmNode {
            size: size_of::<FmNode>(),
            id: FmStr::new("x"),
            label: FmStr::EMPTY,
            node_type: FmStr::new("table"),
            flags: abi::NODE_HAS_CHILDREN,
            values: values.as_ptr(),
            value_count: values.len(),
            chain: FmStrList::new(&chain),
        };
        // SAFETY: `node` and what it points to live for the test.
        let list = unsafe { copy_nodes(&node, 1, &types) }.unwrap();
        assert_eq!((list.id(0), list.label(0), list.node_type(0), list.is_container(0)), ("x", "x", "table", true));
        assert_eq!(
            (list.value(0, 0), list.value(0, 1), list.value(0, 2)),
            (Value::Text("c"), Value::None, Value::Number(7))
        );
        assert_eq!(list.chain(0).collect::<Vec<_>>(), ["deep", ""]);
        assert_eq!(u32::from(list.flags(0)), abi::NODE_HAS_CHILDREN);
        for bad in [FmNode { flags: 0x80, ..node }, FmNode { node_type: FmStr::new("none"), ..node }] {
            // SAFETY: as above.
            assert!(unsafe { copy_nodes(&bad, 1, &types) }.is_err());
        }
        let bad_value = [value(9, 0, FmStr::EMPTY)];
        let bad = FmNode { values: bad_value.as_ptr(), value_count: 1, ..node };
        // SAFETY: as above.
        assert!(unsafe { copy_nodes(&bad, 1, &types) }.is_err());
    }

    #[test]
    fn a_description_is_copied_and_a_malformed_profile_id_refused() {
        let selected = [FmStr::new("::Vfs:p/f/a")];
        let description = FmDescription {
            size: size_of::<FmDescription>(),
            title: FmStr::new("T"),
            address: FmStr::EMPTY,
            status: FmStr::new("3 rows"),
            profile: FmStr::new("table"),
            selected: FmStrList::new(&selected),
        };
        // SAFETY: `description` and its strings live for the test.
        let copied = unsafe { copy_description(&description) }.unwrap();
        assert_eq!((copied.title.as_str(), copied.profile.as_str(), copied.selected.len()), ("T", "table", 1));
        let bad = FmDescription { profile: FmStr::new("no spaces"), ..description };
        // SAFETY: as above.
        assert!(unsafe { copy_description(&bad) }.is_err());
        // SAFETY: a null pointer.
        assert_eq!(unsafe { copy_description(std::ptr::null()) }, Ok(Description::default()));
    }
}
