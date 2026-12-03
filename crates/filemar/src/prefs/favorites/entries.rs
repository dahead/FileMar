//! The rows of a list of the navigation pane (favorites, saved searches): a check box whether the pane shows the
//! entry (where entries can be hidden), its name and path, edit (where entries have more to them), up / down and
//! remove. Where the list can be reordered the rows are also dragged to
//! their new place: an accent line above the row under the pointer shows where the entry lands. What a change
//! does to the list is the caller's [`Apply`].

use super::super::dialog::SettingsDialog;
use super::super::rows::Rows;
use crate::widgets::controls::{help_text, small_button};
use crate::widgets::drag::DragLabel;
use crate::widgets::{Tooltip, checkbox};
use filemar_i18n::t;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    AppContext as _, ClickEvent, Context, CursorStyle, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// One entry of a list as the page shows it, known by its id `K`.
pub(crate) struct Entry<K> {
    pub(crate) key: K,
    pub(crate) path: String,
    pub(crate) name: SharedString,
    /// Left out of the navigation pane (kept in the list).
    pub(crate) hidden: bool,
}

/// A change the user asked for, naming the entry by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op<K> {
    /// Move the entry to this position of the list.
    Move(K, usize),
    Remove(K),
    /// Open the entry's editor.
    Edit(K),
    /// Show the entry in the navigation pane (true) or leave it out.
    Show(K, bool),
}

/// Carries out an [`Op`] on the list.
pub(crate) type Apply<K> = Rc<dyn Fn(Op<K>, &mut SettingsDialog, &mut Window, &mut Context<SettingsDialog>)>;

/// How a list is shown.
pub(crate) struct ListSpec<'a, K> {
    /// Element ids and the drag payload: an entry only drops into its own list.
    pub(crate) id: &'static str,
    pub(crate) entries: &'a [Entry<K>],
    /// Up / down and dragging (not for Explorer's Quick access, whose order is Explorer's).
    pub(crate) reorder: bool,
    /// Tooltip of the remove button.
    pub(crate) remove_tip: &'static str,
    /// A check box per entry whether the navigation pane shows it.
    pub(crate) hideable: bool,
    /// An Edit button per entry.
    pub(crate) editable: bool,
}

/// What a dragged entry carries.
struct EntryDrag<K> {
    list: &'static str,
    key: K,
}

/// Adds the rows of `spec` (the ones matching the search) to the page.
pub(crate) fn rows<K: Copy + PartialEq + 'static>(
    r: &mut Rows,
    spec: ListSpec<K>,
    apply: Apply<K>,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p();
    let count = spec.entries.len();
    let id = spec.id;
    for (i, entry) in spec.entries.iter().enumerate() {
        if !r.visible(&[&entry.path, &entry.name]) {
            continue;
        }
        let key = entry.key;
        let act = |op: Op<K>| {
            let apply = apply.clone();
            cx.listener(move |this, _: &ClickEvent, window, cx| apply(op, this, window, cx))
        };
        let title = if spec.hideable {
            let shown = !entry.hidden;
            checkbox((id, i), shown, entry.name.clone(), p)
                .tooltip(Tooltip::text(t("prefs.show_navigation_pane")))
                .on_click(act(Op::Show(key, !shown)))
                .into_any_element()
        } else {
            div().truncate().child(entry.name.clone()).into_any_element()
        };
        let text = div().flex().flex_col().flex_1().min_w_0().child(title).child(
            help_text(entry.path.clone(), p)
                .pl(px(if spec.hideable { m::SETTINGS_HELP_INDENT } else { 0.0 }))
                .whitespace_nowrap()
                .text_ellipsis_middle(),
        );
        let (can_up, can_down) = (spec.reorder && i > 0, spec.reorder && i + 1 < count);
        let up = small_button((SharedString::from(format!("{id}-up")), i), "↑", can_up, p)
            .tooltip(Tooltip::text(t("common.move_up")))
            .when(can_up, |b| b.on_click(act(Op::Move(key, i - 1))));
        let down = small_button((SharedString::from(format!("{id}-down")), i), "↓", can_down, p)
            .tooltip(Tooltip::text(t("common.move_down")))
            .when(can_down, |b| b.on_click(act(Op::Move(key, i + 1))));
        let remove = small_button((SharedString::from(format!("{id}-remove")), i), "✕", true, p)
            .tooltip(Tooltip::text(spec.remove_tip))
            .on_click(act(Op::Remove(key)));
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
        if spec.editable {
            let edit = small_button((SharedString::from(format!("{id}-edit")), i), t("cloud.edit"), true, p);
            row = row.child(edit.on_click(act(Op::Edit(key))));
        }
        if spec.reorder {
            row = row.child(up).child(down);
        }
        let row = row.child(remove);
        let row = if spec.reorder {
            let (name, apply) = (entry.name.clone(), apply.clone());
            row.on_drag(EntryDrag { list: id, key }, move |_, _, _, cx| {
                let name = name.clone();
                cx.new(|_| DragLabel { name, p })
            })
            .drag_over::<EntryDrag<K>>(move |style, drag, _, _| {
                if drag.list == id && drag.key != key { style.border_color(p.accent) } else { style }
            })
            .on_drop::<EntryDrag<K>>(cx.listener(move |this, drag: &EntryDrag<K>, window, cx| {
                if drag.list == id && drag.key != key {
                    apply(Op::Move(drag.key, i), this, window, cx);
                }
            }))
        } else {
            row
        };
        r.add(row);
    }
}
