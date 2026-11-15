//! The rows of the favorites list: a check box whether the navigation pane shows the
//! entry, its name and path, up / down and remove. Where the list can be reordered the rows are also dragged to
//! their new place: an accent line above the row under the pointer shows where the entry lands. What a change
//! does to the list is the caller's [`Apply`].

use super::super::SettingsDialog;
use super::super::rows::Rows;
use crate::theme::{Palette, metrics as m};
use crate::widgets::controls::{help_text, small_button};
use crate::widgets::{Tooltip, checkbox};
use filemar_core::i18n::t;
use gpui::{
    AppContext as _, ClickEvent, Context, CursorStyle, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// One entry of a list as the page shows it.
pub struct Entry {
    pub path: String,
    pub name: SharedString,
    /// Left out of the navigation pane (kept in the list).
    pub hidden: bool,
}

/// A change the user asked for, by index into the shown list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// Move the entry from the first index to the second.
    Move(usize, usize),
    Remove(usize),
    /// Show the entry in the navigation pane (true) or leave it out.
    Show(usize, bool),
}

/// Carries out an [`Op`] on the list.
pub type Apply = Rc<dyn Fn(Op, &mut SettingsDialog, &mut Context<SettingsDialog>)>;

/// How a list is shown.
pub struct ListSpec<'a> {
    /// Element ids and the drag payload: an entry only drops into its own list.
    pub id: &'static str,
    pub entries: &'a [Entry],
    /// Up / down and dragging (not for Explorer's Quick access, whose order is Explorer's).
    pub reorder: bool,
    /// Tooltip of the remove button.
    pub remove_tip: &'static str,
}

/// What a dragged entry carries.
struct EntryDrag {
    list: &'static str,
    index: usize,
}

/// The label under the pointer while an entry is dragged.
struct DragLabel {
    name: SharedString,
    p: &'static Palette,
}

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        div()
            .px(px(m::SETTINGS_SPACE_M))
            .py(px(m::SETTINGS_SPACE_S))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .bg(p.popup)
            .border_1()
            .border_color(p.divider)
            .text_color(p.text)
            .child(self.name.clone())
    }
}

/// Adds the rows of `spec` (the ones matching the search) to the page.
pub fn rows(r: &mut Rows, spec: ListSpec, apply: Apply, cx: &mut Context<SettingsDialog>) {
    let p = r.p;
    let count = spec.entries.len();
    let id = spec.id;
    for (i, entry) in spec.entries.iter().enumerate() {
        if !r.visible(&[&entry.path, &entry.name]) {
            continue;
        }
        let act = |op: Op| {
            let apply = apply.clone();
            cx.listener(move |this, _: &ClickEvent, _, cx| apply(op, this, cx))
        };
        let shown = !entry.hidden;
        let check = checkbox((id, i), shown, entry.name.clone(), p)
            .tooltip(Tooltip::text(t("prefs.show_navigation_pane")))
            .on_click(act(Op::Show(i, !shown)));
        let text = div().flex().flex_col().flex_1().min_w_0().child(check).child(
            help_text(entry.path.clone(), p).pl(px(m::SETTINGS_HELP_INDENT)).whitespace_nowrap().text_ellipsis_middle(),
        );
        let (can_up, can_down) = (spec.reorder && i > 0, spec.reorder && i + 1 < count);
        let up = small_button((SharedString::from(format!("{id}-up")), i), "↑", can_up, p)
            .tooltip(Tooltip::text(t("common.move_up")))
            .when(can_up, |b| b.on_click(act(Op::Move(i, i - 1))));
        let down = small_button((SharedString::from(format!("{id}-down")), i), "↓", can_down, p)
            .tooltip(Tooltip::text(t("common.move_down")))
            .when(can_down, |b| b.on_click(act(Op::Move(i, i + 1))));
        let remove = small_button((SharedString::from(format!("{id}-remove")), i), "✕", true, p)
            .tooltip(Tooltip::text(spec.remove_tip))
            .on_click(act(Op::Remove(i)));
        let mut row = div()
            .id((SharedString::from(format!("{id}-row")), i))
            .flex()
            .items_center()
            .gap(px(m::SETTINGS_SPACE_S))
            .py(px(m::SETTINGS_SPACE_S / 2.0))
            .border_t_2()
            .border_color(gpui::transparent_black())
            .when(spec.reorder, |row| {
                row.child(
                    div().w(px(16.0)).flex_none().text_color(p.text_tertiary).cursor(CursorStyle::OpenHand).child("≡"),
                )
            })
            .child(text);
        if spec.reorder {
            row = row.child(up).child(down);
        }
        let row = row.child(remove);
        let row = if spec.reorder {
            let (name, apply) = (entry.name.clone(), apply.clone());
            row.on_drag(EntryDrag { list: id, index: i }, move |_, _, _, cx| {
                let name = name.clone();
                cx.new(|_| DragLabel { name, p })
            })
            .drag_over::<EntryDrag>(move |style, drag, _, _| {
                if drag.list == id && drag.index != i { style.border_color(p.accent) } else { style }
            })
            .on_drop::<EntryDrag>(cx.listener(move |this, drag: &EntryDrag, _, cx| {
                if drag.list == id && drag.index != i {
                    apply(Op::Move(drag.index, i), this, cx);
                }
            }))
        } else {
            row
        };
        r.add(row);
    }
}
