//! The views' own worker messages, apart from the list's results: a view's worker sends any message type of the
//! view's own ([`ViewSender::send`]) addressed by the view's [`ViewId`]; the pump hands it to that view's `receive`,
//! which downcasts it. No type outside a view names its messages; what a message is for (a scan's run, a load of the
//! list) is part of the message, so the view can drop one that comes too late.

use filemar_core::settings::ViewId;
use std::any::Any;
use std::sync::Arc;
use std::sync::mpsc::Sender;

/// Wakes the UI when messages are waiting (called from a worker thread).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// A message of a view's own worker; the view downcasts it to its own type.
pub type ViewMsg = Box<dyn Any + Send>;

/// A view's worker message on its way: the view and the message.
pub struct ViewEnvelope {
    pub view: ViewId,
    pub msg: ViewMsg,
}

/// The channel of the views' worker messages and the wake-up of the task that takes them.
#[derive(Clone)]
pub struct ViewLink {
    tx: Sender<ViewEnvelope>,
    wake: Wake,
}

impl ViewLink {
    pub fn new(tx: Sender<ViewEnvelope>, wake: Wake) -> Self {
        Self { tx, wake }
    }

    /// The sending end for the workers of view `view`.
    pub fn sender(&self, view: ViewId) -> ViewSender {
        ViewSender { link: self.clone(), view }
    }
}

/// Sends a view's worker messages from any thread.
#[derive(Clone)]
pub struct ViewSender {
    link: ViewLink,
    view: ViewId,
}

impl ViewSender {
    /// Sends `msg` and wakes the task that hands it to the view.
    pub fn send<M: Any + Send>(&self, msg: M) {
        let envelope = ViewEnvelope { view: self.view, msg: Box::new(msg) };
        if self.link.tx.send(envelope).is_ok() {
            (self.link.wake)();
        }
    }
}
