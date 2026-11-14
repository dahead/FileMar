//! Asking a plugin about a node (API 0.9): each request has a function of its own in the plugin's table and a
//! struct with what it needs. The plugin answers through the host's answer functions, during the call or later.

use super::host_api::JobTopic;
use super::worker::Running;
use crate::protocol::{Answer, Ask, AskWhat, CallId};
use filemar_plugin_api::abi::{
    FmAddress, FmChildrenRequest, FmDescribeRequest, FmReadRequest, FmResolveRequest, FmStatRequest, FmStatus, FmStr,
    FmStrList, FmWriteRequest,
};

/// Hands `ask` (the job `call`) to the plugin; false when the plugin does not answer it – it has no function for
/// it, refused or failed.
pub(super) fn ask(running: &Running, call: CallId, ask: &Ask) -> bool {
    let api = &running.api;
    let chain: Vec<FmStr> = ask.node.chain.iter().map(|id| FmStr::new(id)).collect();
    let root = FmStr::new(&ask.node.root);
    let node = FmAddress { size: size_of::<FmAddress>(), root, chain: FmStrList::new(&chain) };
    running.context.open_job(call, JobTopic::of(&ask.what));
    // SAFETY (every call below): a live plugin table; the request and everything it points to live for the call;
    // only this thread calls the plugin.
    let status = match &ask.what {
        AskWhat::Children { refresh, place } => {
            let request = FmChildrenRequest {
                size: size_of::<FmChildrenRequest>(),
                job: call,
                node,
                refresh: u32::from(*refresh),
                place: *place,
            };
            match api.children {
                Some(children) => unsafe { children(api.plugin, &request) },
                // A plugin without the function has no children to show.
                None => return running.context.answer(call, Answer::Nodes(Box::default())),
            }
        }
        AskWhat::Describe => {
            let request = FmDescribeRequest { size: size_of::<FmDescribeRequest>(), job: call, node };
            match api.describe {
                Some(describe) => unsafe { describe(api.plugin, &request) },
                None => return running.context.answer(call, Answer::Description(Box::default())),
            }
        }
        AskWhat::Resolve { text } => {
            let request =
                FmResolveRequest { size: size_of::<FmResolveRequest>(), job: call, base: node, text: FmStr::new(text) };
            api.resolve.map_or(FmStatus::UNSUPPORTED, |resolve| unsafe { resolve(api.plugin, &request) })
        }
        AskWhat::Stat => {
            let request = FmStatRequest { size: size_of::<FmStatRequest>(), job: call, node };
            api.stat.map_or(FmStatus::UNSUPPORTED, |stat| unsafe { stat(api.plugin, &request) })
        }
        AskWhat::Read { offset, length } => {
            let request =
                FmReadRequest { size: size_of::<FmReadRequest>(), job: call, node, offset: *offset, length: *length };
            api.read.map_or(FmStatus::UNSUPPORTED, |read| unsafe { read(api.plugin, &request) })
        }
        AskWhat::Write { offset, bytes, flags } => {
            let request = FmWriteRequest {
                size: size_of::<FmWriteRequest>(),
                job: call,
                node,
                offset: *offset,
                bytes: bytes.0.as_ptr(),
                byte_count: bytes.0.len(),
                flags: *flags,
            };
            api.write.map_or(FmStatus::UNSUPPORTED, |write| unsafe { write(api.plugin, &request) })
        }
    };
    if status != FmStatus::OK {
        running.context.close_job(call);
    }
    status == FmStatus::OK
}
