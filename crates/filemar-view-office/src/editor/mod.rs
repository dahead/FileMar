//! The sheet the user writes on, held before their eyes ([`Editor`]): that of a task or a project ([`writing_sheet`],
//! [`subject`]), the time worked on a project ([`times`]) or a sticky note ([`sticky`]). What is written is in the office at once; all that is written on an open sheet is taken back as one
//! change.

pub(crate) mod parts;
mod sticky;
mod subject;
mod times;
mod writing_sheet;

use crate::board::{HeldSheet, Pinned, ToOpen};
use crate::keeper::keeper;
use crate::model::{ProjectId, WorkingHours};
use crate::viewer::before_eyes;
use filemar_audio::sound::Sound;
use filemar_core::tags::TagList;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::glam::Vec3;
use gpui::space::{Camera, Sheet};
use gpui::{AnyElement, App, AppContext as _, Entity, IntoElement as _, Window, px, size};
use sticky::StickyEditor;
use subject::Subject;
use times::TimesEditor;
use writing_sheet::SheetEditor;

/// Whether the user goes on writing on a sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Writing {
    #[default]
    GoesOn,
    /// They put it back.
    Done,
    /// They put it back and put this project on the desk.
    Leads(ProjectId),
    /// They put it back to look at what lies on the desk.
    ToDesk,
    /// They put it back and take the time worked on this project.
    ToTimes(ProjectId),
}

enum Kind {
    Sheet(Entity<SheetEditor>),
    Times(Entity<TimesEditor>),
    StickyNote(Entity<StickyEditor>),
}

/// The open sheet. Dropping it puts it back.
pub(crate) struct Editor {
    kind: Kind,
    sheet: Sheet,
}

impl Editor {
    pub(crate) fn open(
        to_open: ToOpen,
        hours: &WorkingHours,
        tags: &TagList,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Editor> {
        let sheet = |subject, change, window: &mut Window, cx: &mut App| {
            let (hours, tags) = (hours.clone(), tags.clone());
            Kind::Sheet(cx.new(|cx| SheetEditor::new(subject, change, hours, tags, window, cx)))
        };
        let kind = match to_open {
            ToOpen::Task(task, change) => sheet(Subject::Task(task), change, window, cx),
            ToOpen::Project(project, change) => sheet(Subject::Project(project), change, window, cx),
            ToOpen::Times(project) => Kind::Times(cx.new(|cx| TimesEditor::new(project, window, cx))),
            ToOpen::StickyNote(note) => Kind::StickyNote(cx.new(|cx| StickyEditor::of(note, window, cx))),
            ToOpen::NewStickyNote(board, spot) => {
                Kind::StickyNote(cx.new(|cx| StickyEditor::blank(board, spot, window, cx)))
            }
        };
        let extent = kind.size(cx);
        let sheet = Sheet::new(size(px(extent.x), px(extent.y))).ok()?;
        Some(Editor { kind, sheet })
    }

    /// Whether the user goes on writing. A sheet that is gone from the office is done with.
    pub(crate) fn writing(&self, cx: &App) -> Writing {
        match &self.kind {
            Kind::Sheet(editor) => editor.read(cx).writing(cx),
            Kind::Times(editor) => editor.read(cx).writing(cx),
            Kind::StickyNote(editor) => editor.read(cx).writing(),
        }
    }

    /// What is heard when the sheet is put back; one that was thrown away was heard already.
    pub(crate) fn put_back_sound(&self, cx: &App) -> Option<Sound> {
        match &self.kind {
            Kind::Sheet(editor) => {
                let is_there = keeper(cx).office(cx).has(editor.read(cx).subject().sheet());
                is_there.then_some(Sound::Pin)
            }
            Kind::Times(_) | Kind::StickyNote(_) => Some(Sound::Paper),
        }
    }

    /// What on the board the sheet is, once it hangs there.
    pub(crate) fn pinned(&self, cx: &App) -> Option<Pinned> {
        match &self.kind {
            Kind::Sheet(editor) => Some(editor.read(cx).subject().pinned()),
            Kind::Times(_) => Some(Pinned::ProjectCard),
            Kind::StickyNote(editor) => editor.read(cx).note().map(Pinned::StickyNote),
        }
    }

    /// The sheet as it is held before the eyes of `camera`, as large in the picture in `area` as its elements want to
    /// be, or as fits. It is held where the paper on the board is seen, `place` in the room, as far as all of it stays
    /// in the picture.
    pub(crate) fn held(&self, camera: Camera, area: Rect, place: Option<Vec3>, cx: &App) -> HeldSheet {
        /// The room left around it, in pixels.
        const MARGIN: f32 = 12.0;
        let wanted = self.kind.size(cx);
        let room = Rect::from_min_max(area.min + v2(MARGIN, MARGIN), area.max - v2(MARGIN, MARGIN));
        let size = wanted * (room.width() / wanted.x).min(room.height() / wanted.y).clamp(0.1, 1.0);
        let seen = place.and_then(|place| camera.seen_at(place, area.width() / area.height()));
        let middle =
            seen.map_or(area.center(), |at| area.center() + v2(at.x * area.width() / 2.0, -at.y * area.height() / 2.0));
        let most = room.max - size;
        let corner = middle - size * 0.5;
        let corner = v2(corner.x.min(most.x).max(room.left()), corner.y.min(most.y).max(room.top()));
        let (size, placement) = before_eyes(camera, area, Rect::from_min_size(corner, size));
        HeldSheet { sheet: self.sheet, size, placement }
    }

    pub(crate) fn sheet(&self) -> Sheet {
        self.sheet
    }

    pub(crate) fn element(&self) -> AnyElement {
        match &self.kind {
            Kind::Sheet(editor) => editor.clone().into_any_element(),
            Kind::Times(editor) => editor.clone().into_any_element(),
            Kind::StickyNote(editor) => editor.clone().into_any_element(),
        }
    }
}

impl Kind {
    /// The size its elements are laid out in, in pixels.
    fn size(&self, cx: &App) -> V2 {
        match self {
            Kind::Sheet(editor) => editor.read(cx).subject().size(),
            Kind::Times(_) => times::SIZE,
            Kind::StickyNote(_) => sticky::SIZE,
        }
    }
}
