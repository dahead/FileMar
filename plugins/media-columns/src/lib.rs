//! filemar's media columns plugin: the columns "Dimensions" (pixel size of images and videos) and "Duration"
//! (playing time of MP4 / MOV / M4A, WAV, FLAC and MP3) in the details view, read from the file headers only
//! ([`media`]). The facts of every folder filemar shows are read on the plugin's own thread ([`worker`]) and handed
//! over as the values of the plugin's two fields, so the columns sort like any plugin column.

mod media;
mod scan;
mod worker;

use filemar_plugin_api::{Align, Event, Events, Field, FolderReason, Host, Plugin};
use worker::{Job, Worker};

/// The fields' ids (each a column where it has values).
pub(crate) const DIMENSIONS: &str = "dimensions";
pub(crate) const DURATION: &str = "duration";

struct MediaColumns {
    worker: Worker,
}

impl Plugin for MediaColumns {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_field(&Field {
            id: DIMENSIONS,
            title: "Dimensions",
            description: "Width × height of images and videos in pixels.",
            width: 110,
            sort: true,
            ..Field::default()
        })
        .map_err(e)?;
        host.register_field(&Field {
            id: DURATION,
            title: "Duration",
            description: "Playing time of video and audio files.",
            width: 80,
            align: Align::Right,
            sort: true,
            ..Field::default()
        })
        .map_err(e)?;
        let worker = Worker::start(host)?;
        host.subscribe(Events::FOLDER).map_err(e)?;
        Ok(MediaColumns { worker })
    }

    fn event(&mut self, event: &Event<'_>) {
        let Event::Folder { folder, reason, names } = event else { return };
        // The watcher names the items that changed (none: too many or not known – read them all).
        let names = (*reason == FolderReason::Changed && !names.is_empty())
            .then(|| names.iter().map(|n| (*n).to_owned()).collect());
        self.worker.send(Job { folder: (*folder).to_owned(), names });
    }
}

filemar_plugin_api::export_plugin!(MediaColumns);
