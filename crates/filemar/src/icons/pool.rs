//! The worker pool: the icon and the thumbnail queue with their threads ([`super::worker`]), the folder generations
//! still shown (requests of others are skipped), and the results waiting for the UI thread.

use super::worker::{self, Done, Live, Queue, Request};
use filemar_view::icon::IconGeneration;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

pub(super) struct Pool {
    queue: Arc<Queue>,
    /// Thumbnails wait in a queue of their own (slow, see [`worker`]).
    thumbs: Arc<Queue>,
    rx: Receiver<Done>,
    live: Live,
}

impl Pool {
    /// Starts the worker threads; `wake` is called when results are waiting.
    pub(super) fn start(wake: worker::Wake) -> Self {
        let queue = Arc::new(Queue::default());
        let thumbs = Arc::new(Queue::default());
        let live = Live::default();
        let (tx, rx) = channel();
        let (n, t) = (worker::ICON_WORKERS, worker::THUMB_WORKERS);
        worker::spawn("icons", n, queue.clone(), live.clone(), tx.clone(), wake.clone());
        worker::spawn("thumbs", t, thumbs.clone(), live.clone(), tx, wake);
        Pool { queue, thumbs, rx, live }
    }

    /// Asks the workers; thumbnails go to their own queue.
    pub(super) fn push(&self, request: Request) {
        let queue = if request.key.is_thumbnail() { &self.thumbs } else { &self.queue };
        queue.push(request);
    }

    /// A list shows another folder: `old` (its previous generation, if any) is no longer shown and its waiting
    /// requests go; returns the generation for the new folder's requests.
    pub(super) fn new_folder(&mut self, old: Option<IconGeneration>) -> IconGeneration {
        let generation = IconGeneration::new();
        {
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(old) = &old {
                live.remove(old);
            }
            live.insert(generation);
        }
        if let Some(old) = old {
            self.queue.drop_generation(old);
            self.thumbs.drop_generation(old);
        }
        generation
    }

    /// The list owning generation `generation` went away: its waiting requests go.
    pub(super) fn release(&self, generation: IconGeneration) {
        self.live.lock().unwrap_or_else(|e| e.into_inner()).remove(&generation);
        self.queue.drop_generation(generation);
        self.thumbs.drop_generation(generation);
    }

    /// The next result waiting, if any.
    pub(super) fn try_recv(&self) -> Option<Done> {
        self.rx.try_recv().ok()
    }
}
