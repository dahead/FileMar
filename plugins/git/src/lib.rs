//! filemar's Git plugin. In a Git repository it shows each item's state – a letter in the "Git" column and the
//! item's name in the state's color in every view (a folder takes the most important state below it) – and the
//! branch in the status bar. `git status` runs on the plugin's own thread ([`worker`]) whenever a list shows a
//! folder, the user refreshes it or its items change; [`status`] parses the output.

mod safe;
mod status;
mod worker;

use filemar_plugin_api::{Align, Color, Error, Event, Events, Field, Host, Mark, Plugin};
use status::GitState;

/// The field whose column the state letters go into.
const COLUMN: &str = "state";

struct GitPlugin {
    worker: worker::Worker,
}

impl Plugin for GitPlugin {
    fn load(host: Host) -> Result<Self, String> {
        register(&host).map_err(|e| e.to_string())?;
        let worker = worker::Worker::start(host)?;
        // Subscribing sends the folders shown right now, so the worker must exist first.
        host.subscribe(Events::FOLDER).map_err(|e| e.to_string())?;
        Ok(GitPlugin { worker })
    }

    fn event(&mut self, event: &Event<'_>) {
        if let Event::Folder { folder, .. } = event {
            self.worker.request(folder);
        }
    }
}

fn register(host: &Host) -> Result<(), Error> {
    host.register_field(&Field {
        id: COLUMN,
        title: "Git",
        description: "Git state of the item (in repositories)",
        width: 44,
        align: Align::Center,
        // Sort, group ("Modified", "Untracked", …) and filter by the state.
        sort: true,
        group: true,
        filter: true,
        ..Field::default()
    })?;
    for state in GitState::ALL {
        host.register_mark(&Mark {
            id: state.id(),
            column: COLUMN,
            text: state.letter(),
            label: state.label(),
            color: color(state),
            color_name: true,
            ..Mark::default()
        })?;
    }
    Ok(())
}

/// A state's color in light and dark themes (the usual editor colors).
fn color(state: GitState) -> Color {
    match state {
        GitState::Modified => Color::themed(0x9A6700, 0xD29922),
        GitState::Added | GitState::Untracked => Color::themed(0x1A7F37, 0x3FB950),
        GitState::Renamed => Color::themed(0x0969DA, 0x58A6FF),
        GitState::Deleted | GitState::Conflicted => Color::themed(0xCF222E, 0xF85149),
        GitState::Ignored => Color::themed(0x8C959F, 0x6E7681),
    }
}

filemar_plugin_api::export_plugin!(GitPlugin);
