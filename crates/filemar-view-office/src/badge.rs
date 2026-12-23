//! What the user works on is known by its name and color wherever it is seen in the office ([`Badge`]): on the name
//! plate, the calendar, the desk pad, the timer's card and the computer.

use crate::board::paper::tag_colors;
use crate::model::{Board, Office, Project};
use filemar_core::tags::TagList;
use filemar_i18n::t;
use filemar_ui_base::color::hex;
use gpui::Rgba;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

/// The color of what belongs to no project.
const GENERAL: Rgba = hex(0x6B7078);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Badge {
    pub(crate) name: String,
    pub(crate) color: Rgba,
    pub(crate) favorite: bool,
}

impl Badge {
    /// The badge of `project`, or of what belongs to none.
    pub(crate) fn of(project: Option<&Project>, list: &TagList) -> Badge {
        let name = project.map_or_else(|| t("office.without_project").to_owned(), |project| project.name.to_string());
        let color = project.map_or(GENERAL, |project| project_color(project, list));
        Badge { name, color, favorite: project.is_some_and(|project| project.favorite) }
    }

    pub(crate) fn of_board(board: Board, office: &Office, list: &TagList) -> Badge {
        Badge::of(board.project().and_then(|id| office.project(id)), list)
    }
}

/// The color a project is known by: that of its first tag, or without one a color of its own.
pub(crate) fn project_color(project: &Project, list: &TagList) -> Rgba {
    const OWN: [Rgba; 6] = [hex(0x2F8F4E), hex(0xD9480F), hex(0x1C63C9), hex(0x8A3FC4), hex(0xB3266B), hex(0x0B7A83)];
    tag_colors(&project.tags, list).next().unwrap_or_else(|| {
        let mut hasher = DefaultHasher::new();
        project.id().hash(&mut hasher);
        OWN[(hasher.finish() % OWN.len() as u64) as usize]
    })
}
