//! The views' own worker messages, apart from the list's results: a view's worker sends any message type of the
//! view's own ([`ViewSender::send`]) addressed by the view's [`ViewId`]; the pump hands it to that view's `receive`,
//! which downcasts it. No type outside a view names its messages.

use std::any::Any;
use std::sync::Arc;
use std::sync::mpsc::Sender;

/// Wakes the UI when messages are waiting (called from a worker thread).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// A view's stable id ("timeline"), the address of its worker messages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ViewId(pub &'static str);

/// A message of a view's own worker; the view downcasts it to its own type.
pub type ViewMsg = Box<dyn Any + Send>;

/// A view's worker message on its way: the view, the run it is for (a scan or load generation), the message.
pub struct ViewEnvelope {
    pub view: ViewId,
    pub run: u64,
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
    /// Sends `msg` for run `run` and wakes the task that hands it to the view.
    pub fn send<M: Any + Send>(&self, run: u64, msg: M) {
        let envelope = ViewEnvelope { view: self.view, run, msg: Box::new(msg) };
        if self.link.tx.send(envelope).is_ok() {
            (self.link.wake)();
        }
    }
}
