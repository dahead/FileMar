//! API 0.9: the state of a list that shows nodes, answered by filemar (blocking, see
//! [`super::HostContext::query`]) and handed to the plugin as the ABI's nodes.

use super::{context, list_ref, status};
use crate::protocol::{NodeList, NodeListInfo, Query, Reply, Value};
use filemar_plugin_api::abi::{
    FmListRef, FmNode, FmNodeListInfo, FmNodeListSink, FmStatus, FmStr, FmStrList, FmValue, NODE_ALL, VALUE_NONE,
    VALUE_NUMBER, VALUE_TEXT,
};
use std::ffi::c_void;

pub(super) unsafe extern "C" fn get_node_list(
    host: *mut c_void,
    list: *const FmListRef,
    user: *mut c_void,
    sink: FmNodeListSink,
) -> FmStatus {
    // SAFETY: our pointer and a reference valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, list) = (context(host), list_ref(list)?);
            let Reply::Nodes(info) = ctx.fetch(Query::Nodes(list))? else { return Err(FmStatus::FAILED) };
            // SAFETY: the sink and user pointer of the plugin; everything lives for the call.
            hand_nodes(&info, user, sink);
            Ok(())
        })()
    })
}

/// The nodes of `list` as the ABI's structs: the values and the chain segments of all nodes in one vector each,
/// and per node where its own start.
fn raw_parts(list: &NodeList) -> (Vec<FmValue>, Vec<FmStr>, Vec<(usize, usize)>) {
    let (mut values, mut segments, mut starts) = (Vec::new(), Vec::new(), Vec::with_capacity(list.len()));
    for i in 0..list.len() {
        starts.push((values.len(), segments.len()));
        values.extend(list.values_of(i).map(|value| {
            let (kind, number, text) = match value {
                Value::None => (VALUE_NONE, 0, FmStr::EMPTY),
                Value::Text(text) => (VALUE_TEXT, 0, FmStr::new(text)),
                Value::Number(number) => (VALUE_NUMBER, number, FmStr::EMPTY),
            };
            FmValue { size: size_of::<FmValue>(), kind, number, text }
        }));
        segments.extend(list.chain(i).map(FmStr::new));
    }
    (values, segments, starts)
}

/// # Safety
/// `sink` and `user` must be the plugin's, valid for the call.
unsafe fn hand_nodes(info: &NodeListInfo, user: *mut c_void, sink: FmNodeListSink) {
    let list = &info.nodes;
    let (values, segments, starts) = raw_parts(list);
    let nodes: Vec<FmNode> = (0..list.len())
        .map(|i| {
            let (first_value, first_segment) = starts[i];
            let end = starts.get(i + 1).copied().unwrap_or((values.len(), segments.len()));
            FmNode {
                size: size_of::<FmNode>(),
                id: FmStr::new(list.id(i)),
                label: FmStr::new(list.label(i)),
                node_type: FmStr::new(list.node_type(i)),
                // Only the flags of the API: what filemar keeps besides is its own.
                flags: u32::from(list.flags(i)) & NODE_ALL,
                values: values[first_value..end.0].as_ptr(),
                value_count: end.0 - first_value,
                chain: FmStrList::new(&segments[first_segment..end.1]),
            }
        })
        .collect();
    let fields: Vec<FmStr> = info.fields.iter().map(|f| FmStr::new(f)).collect();
    let raw = FmNodeListInfo {
        size: size_of::<FmNodeListInfo>(),
        window: FmStr::new(&info.window),
        tab: info.tab,
        pane: info.pane,
        container: FmStr::new(&info.container),
        plugin: FmStr::new(&info.plugin),
        fields: FmStrList::new(&fields),
        nodes: nodes.as_ptr(),
        node_count: nodes.len(),
        selected: info.selected.as_ptr(),
        selected_count: info.selected.len(),
        focused: info.focused.map_or(-1, i64::from),
    };
    // SAFETY: guaranteed by the caller; everything lives until the sink returns.
    unsafe { sink(user, &raw) };
}
