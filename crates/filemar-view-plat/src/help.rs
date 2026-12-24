//! The key help over the level: every action with the keys that do it (the one bound to it and the fixed ones, the
//! arrow keys and Enter), what Shift and Ctrl+arrows do, type-ahead, and what the mouse does, in two columns as wide
//! as their texts. The actions are named as on the settings' Keyboard shortcuts page, so the help always matches the
//! bindings.

use super::hud::PlatHud;
use super::prefs::Prefs;
use super::settings::action_label;
use crate::model::Action;
use filemar_i18n::{t, tf};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::explore::keys::ExploreAction;
use filemar_view::explore::panel::ROW;
use filemar_view::explore::plate::Plate;

/// The columns the rows are split into, the space between two of them, and the one between a row's keys and what
/// they do.
const COLUMNS: usize = 2;
const COLUMN_GAP: f32 = 28.0;
const GAP: f32 = 12.0;
/// The space between the panel's edge and its text.
const PAD: f32 = 12.0;
/// Where the first row's middle lies below the panel's top, in rows (under the title).
const FIRST_ROW: f32 = 1.6;
/// What stands between two keys of the same action.
const KEY_SEPARATOR: &str = " / ";

/// A line of the help: the keys (or what the mouse does) and what they do.
struct HelpRow {
    keys: String,
    does: &'static str,
}

/// How wide a column's keys and its texts are.
#[derive(Clone, Copy)]
struct ColumnWidths {
    keys: f32,
    does: f32,
}

impl ColumnWidths {
    /// As wide as the widest of `rows`.
    fn of(rows: &[HelpRow], pt: &mut Painter, look: Plate) -> ColumnWidths {
        let mut widest = |text: &str| f32::from(pt.shape(text, Size::Small, look.text).width());
        rows.iter().fold(ColumnWidths { keys: 0.0, does: 0.0 }, |w, row| ColumnWidths {
            keys: w.keys.max(widest(&row.keys)),
            does: w.does.max(widest(row.does)),
        })
    }

    fn total(self) -> f32 {
        self.keys + GAP + self.does
    }
}

/// Every row of the help: the actions in the settings' order, what Shift and Ctrl+arrows do, type-ahead, the mouse.
fn rows(prefs: &Prefs) -> Vec<HelpRow> {
    let bindings = &prefs.own.keys;
    let actions = Action::ALL.iter().map(|&a| HelpRow {
        keys: bindings.keys_of(a).map(|k| k.label()).collect::<Vec<_>>().join(KEY_SEPARATOR),
        does: action_label(a),
    });
    let keyboard = filemar_ui_base::keys::keyboard();
    let command = keyboard.command().label(keyboard);
    let more = [
        (t("cmd.shift").to_owned(), t("plat.help_shift")),
        (format!("{command}+← / {command}+→"), t("plat.help_dash")),
        (format!("{command}+↑ / {command}+↓"), t("plat.help_storey")),
        (t("plat.help_type_keys").to_owned(), t("plat.help_type")),
        (t("plat.help_click_keys").to_owned(), t("plat.help_click")),
        (t("plat.help_double_click_keys").to_owned(), t("plat.help_double_click")),
        (tf!("plat.help_ctrl_click_keys", command), t("plat.help_ctrl_click")),
        (t("plat.help_shift_click_keys").to_owned(), t("plat.help_shift_click")),
        (t("plat.help_middle_click_keys").to_owned(), t("plat.help_middle_click")),
        (t("plat.help_drag_keys").to_owned(), t("plat.help_drag")),
        (tf!("plat.help_wheel_keys", command), t("plat.help_wheel")),
    ];
    actions.chain(more.map(|(keys, does)| HelpRow { keys, does })).collect()
}

impl PlatHud {
    /// Paints the key help in the middle of `a`; a click into it does nothing, one outside closes it. Where the view
    /// is too small for it, the rows move together and their texts are shortened.
    pub(super) fn paint_keys(&mut self, a: Rect, pt: &mut Painter, prefs: &Prefs) {
        let rows = rows(prefs);
        let per_column = rows.len().div_ceil(COLUMNS);
        let columns: Vec<(&[HelpRow], ColumnWidths)> =
            rows.chunks(per_column).map(|rows| (rows, ColumnWidths::of(rows, pt, prefs.plate))).collect();
        let gaps = COLUMN_GAP * (columns.len() - 1) as f32 + 2.0 * PAD;
        let wanted = columns.iter().map(|(_, w)| w.total()).sum::<f32>();
        let r = self.panel_frame(a, prefs, pt, (per_column, t("plat.keys_title")), wanted + gaps);
        self.hits.panel.set(Vec::new());
        let Plate { text, dim, .. } = prefs.plate;
        let missing = (wanted + gaps - r.width()).max(0.0) / columns.len() as f32;
        let first = r.top() + ROW * FIRST_ROW;
        let row_h = ROW.min((r.bottom() - PAD - first) / per_column as f32);
        let mut left = r.left() + PAD;
        for (rows, widths) in columns {
            let does_w = (widths.does - missing).max(0.0);
            for (i, row) in rows.iter().enumerate() {
                let y = first + row_h * i as f32;
                pt.text(v2(left + widths.keys, y), Align::Right, &row.keys, Size::Small, text);
                let (does, _) = pt.name_line_in(row.does, Size::Small, dim, does_w);
                pt.line(&does, left + widths.keys + GAP, y, Size::Small);
            }
            left += widths.keys + GAP + does_w + COLUMN_GAP;
        }
    }
}
