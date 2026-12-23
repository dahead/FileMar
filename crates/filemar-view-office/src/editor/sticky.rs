//! A sticky note to write on ([`StickyEditor`]): its text and the color of its paper. It is stuck to the board with the
//! first letter, and one without a text comes off again.

use super::Writing;
use super::parts::{Choice, button};
use crate::board::paper::{INK, sticky_paper};
use crate::board::sticky_spot;
use crate::keeper::keeper;
use crate::model::{Board, ChangeId, Note, Office, Sheet, Spot, StickyColor, StickyNoteId};
use crate::paper_font::paper_font;
use filemar_i18n::t;
use filemar_ui_base::color::hex_alpha;
use filemar_ui_base::geom::{V2, v2};
use gpui::{
    AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};
use gpui_text_input::{InputEvent, TextInput};

/// The size it is laid out in, in pixels.
pub(super) const SIZE: V2 = v2(300.0, 300.0);
const ROWS: usize = 8;

pub(super) struct StickyEditor {
    /// The note on the board; `None` while nothing is written on it.
    note: Option<StickyNoteId>,
    board: Board,
    /// Where a new one is stuck; `None`: where there is room.
    spot: Option<Spot>,
    color: StickyColor,
    change: ChangeId,
    text: Entity<TextInput>,
    writing: Writing,
    _written: Subscription,
}

impl StickyEditor {
    /// An empty note for `spot` of `board`.
    pub(super) fn blank(board: Board, spot: Option<Spot>, window: &mut Window, cx: &mut Context<Self>) -> StickyEditor {
        StickyEditor::new(None, board, spot, StickyColor::default(), String::new(), window, cx)
    }

    /// The note `id` of the board.
    pub(super) fn of(id: StickyNoteId, window: &mut Window, cx: &mut Context<Self>) -> StickyEditor {
        let note = keeper(cx).office(cx).sticky_notes().find(|note| note.id() == id);
        let board = note.map_or(Board::General, |note| note.board());
        let (color, text) = note.map_or_else(Default::default, |note| (note.color, note.text.to_string()));
        StickyEditor::new(Some(id), board, None, color, text, window, cx)
    }

    fn new(
        note: Option<StickyNoteId>,
        board: Board,
        spot: Option<Spot>,
        color: StickyColor,
        written: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> StickyEditor {
        let end = written.len();
        let text = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("office.note_hint")).multiline(ROWS);
            input.set_text(written, cx);
            input.select(end..end, cx);
            input
        });
        TextInput::focus(&text, window, cx);
        let written = cx.subscribe_in(&text, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Changed => this.write(cx),
            InputEvent::Cancel => {
                this.writing = Writing::Done;
                window.refresh();
            }
            InputEvent::Submit | InputEvent::Blur | InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste => {}
        });
        StickyEditor {
            note,
            board,
            spot,
            color,
            change: ChangeId::new(),
            text,
            writing: Writing::default(),
            _written: written,
        }
    }

    pub(super) fn note(&self) -> Option<StickyNoteId> {
        self.note
    }

    pub(super) fn writing(&self) -> Writing {
        self.writing
    }

    /// Puts what is written into the office.
    fn write(&mut self, cx: &mut Context<Self>) {
        let text = Note::parse(self.text.read(cx).text());
        let (color, board, spot) = (self.color, self.board, self.spot);
        let mut id = self.note;
        let mut write = |office: &mut Office| match (id, text.clone()) {
            (Some(note), Some(text)) => {
                if let Some(note) = office.sticky_note_mut(note) {
                    note.text = text;
                    note.color = color;
                }
            }
            (Some(note), None) => {
                office.discard(Sheet::StickyNote(note));
                id = None;
            }
            (None, Some(text)) => {
                let spot = spot.unwrap_or_else(|| sticky_spot(office, board));
                // A project that is gone took its board with it.
                id = office.stick(text, color, board, spot).ok();
            }
            (None, None) => {}
        };
        keeper(cx).change(self.change, &mut write, cx);
        // A note that came off and is written on again goes back to where it was.
        let office = keeper(cx).office(cx);
        self.spot = office.sticky_notes().find(|note| Some(note.id()) == id).map(|note| note.spot()).or(self.spot);
        self.note = id;
    }
}

impl Render for StickyEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        const COLORS: [StickyColor; 5] =
            [StickyColor::Yellow, StickyColor::Pink, StickyColor::Green, StickyColor::Blue, StickyColor::Orange];
        const SWATCH: f32 = 20.0;
        let papers = COLORS.into_iter().enumerate().map(|(index, color)| {
            let pick = cx.listener(move |this: &mut Self, _, _, cx| {
                this.color = color;
                this.write(cx);
                cx.notify();
            });
            button(("paper", index), Choice::of(color == self.color), pick).p(px(4.0)).child(
                div().size(px(SWATCH)).bg(sticky_paper(color)).border_1().border_color(hex_alpha(0x000000, 0.35)),
            )
        });
        div()
            .size_full()
            .occlude()
            .font_family(paper_font(window))
            .flex()
            .flex_col()
            .bg(sticky_paper(self.color))
            .text_color(INK)
            .child(div().h(px(28.0)).flex_none().bg(hex_alpha(0x000000, 0.045)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(16.0))
                    .py(px(8.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(19.0))
                    .line_height(px(26.0))
                    .child(self.text.clone()),
            )
            .child(div().flex_none().flex().gap(px(4.0)).p(px(8.0)).children(papers))
    }
}
