//! Reads of virtual file systems (API 0.9) that the supervisor routes: a request to a plugin whose answer may come
//! later in batches ([`ReadMsg`]), tied to its call number (the job).

use crate::protocol::{CallId, PluginKey, Provided};
use std::collections::HashMap;
use std::sync::mpsc::Sender;

/// What a read hears, in order: the plugin's answer, then – after [`Provided::Pending`] – its batches.
#[derive(Debug, PartialEq)]
pub enum ReadMsg {
    /// The answer to the request; `None`: nothing (the plugin is not running, failed or broke the limits).
    Answer(Option<Provided>),
    /// A batch of a pending read ([`Provided::Entries`], [`Provided::Message`], [`Provided::Error`]) or the answer
    /// to a pending address ([`Provided::Path`], [`Provided::Error`]); `done`: nothing follows.
    Batch { data: Provided, done: bool },
}

struct Read {
    /// The plugin's key once the request was sent.
    plugin: Option<PluginKey>,
    tx: Sender<ReadMsg>,
}

/// The reads in flight. Dropping one (or all, when the host is lost) closes its channel: the reader sees the end.
#[derive(Default)]
pub(super) struct Reads {
    map: HashMap<CallId, Read>,
}

impl Reads {
    pub fn start(&mut self, call: CallId, plugin: PluginKey, tx: Sender<ReadMsg>) {
        self.map.insert(call, Read { plugin: Some(plugin), tx });
    }

    /// The plugin answered `call`; false when it is no read. A read stays open after [`Provided::Pending`].
    pub fn answer(&mut self, call: CallId, data: Option<Provided>) -> bool {
        let Some(read) = self.map.get(&call) else { return false };
        let pending = data == Some(Provided::Pending);
        if read.tx.send(ReadMsg::Answer(data)).is_err() || !pending {
            self.map.remove(&call);
        }
        true
    }

    /// A batch of `plugin`'s read `job` (another plugin cannot answer it).
    pub fn batch(&mut self, plugin: PluginKey, job: CallId, data: Provided, done: bool) {
        let Some(read) = self.map.get(&job).filter(|r| r.plugin == Some(plugin)) else { return };
        let ends = done || !matches!(data, Provided::Entries(_));
        if read.tx.send(ReadMsg::Batch { data, done: ends }).is_err() || ends {
            self.map.remove(&job);
        }
    }

    /// Forgets the read `call`; its plugin, when it was sent to one.
    pub fn cancel(&mut self, call: CallId) -> Option<PluginKey> {
        self.map.remove(&call).and_then(|r| r.plugin)
    }

    /// The plugin is gone: its reads end.
    pub fn drop_plugin(&mut self, plugin: PluginKey) {
        self.map.retain(|_, r| r.plugin != Some(plugin));
    }

    pub fn clear(&mut self) {
        self.map.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_pending_read_gets_its_batches_until_the_last() {
        let (tx, rx) = channel();
        let mut reads = Reads::default();
        reads.start(5, 1, tx);
        assert!(reads.answer(5, Some(Provided::Pending)));
        reads.batch(2, 5, Provided::Pending, false);
        reads.batch(1, 5, Provided::Entries(Default::default()), false);
        reads.batch(1, 5, Provided::Error("gone".into()), false);
        reads.batch(1, 5, Provided::Entries(Default::default()), true);
        let got: Vec<ReadMsg> = rx.try_iter().collect();
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!(got[2], ReadMsg::Batch { data: Provided::Error("gone".into()), done: true });
        assert!(!reads.answer(5, None));
    }
}
