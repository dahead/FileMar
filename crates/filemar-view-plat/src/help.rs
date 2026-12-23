//! The key help over the level: every action with the keys that do it (the one bound to it and the fixed ones, the
//! arrow keys and Enter), what Shift, Ctrl+click and Shift+click do, and below them the mouse and type-ahead, in two columns. The
//! actions are named as on the settings' Keyboard shortcuts page, so the help always matches the bindings.

use super::hud::PlatHud;
use super::prefs::Prefs;
use super::settings::action_label;
use crate::model::Action;
use filemar_i18n::t;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::explore::keys::ExploreAction;
use filemar_view::explore::panel::{ROW, WIDTH};
use filemar_view::explore::plate::Plate;

/// The columns the rows are split into, the panel's width, the width of a row's keys and the space after them.
const COLUMNS: usize = 2;
const PANEL_W: f32 = WIDTH * 1.75;
const KEYS_W: f32 = 100.0;
const GAP: f32 = 12.0;
/// The space between the panel's edge and its text.
const PAD: f32 = 12.0;
/// Where the first row's middle lies below the panel's top, in rows (under the title).
const FIRST_ROW: f32 = 1.6;
/// What stands between two keys of the same action.
const KEY_SEPARATOR: &str = " / ";

/// A line of the help: the keys (or key and mouse button) and what they do.
struct HelpRow {
    keys: String,
    does: &'static str,
}

/// Every row of the help: the actions in the settings' order, then Shift, Ctrl+click, Shift+click and Ctrl+arrows.
fn rows(prefs: &Prefs) -> Vec<HelpRow> {
    let bindings = &prefs.own.keys;
    let actions = Action::ALL.iter().map(|&a| HelpRow {
        keys: bindings.keys_of(a).map(|k| k.label()).collect::<Vec<_>>().join(KEY_SEPARATOR),
        does: action_label(a),
    });
    let extra = [
        HelpRow { keys: t("cmd.shift").to_owned(), does: t("plat.help_shift") },
        HelpRow { keys: t("plat.help_ctrl_click_keys").to_owned(), does: t("plat.help_ctrl_click") },
        HelpRow { keys: t("plat.help_shift_click_keys").to_owned(), does: t("plat.help_shift_click") },
        HelpRow { keys: format!("{0}+← / {0}+→", t("cmd.ctrl")), does: t("plat.help_dash") },
        HelpRow { keys: format!("{0}+↑ / {0}+↓", t("cmd.ctrl")), does: t("plat.help_storey") },
    ];
    actions.chain(extra).collect()
}

impl PlatHud {
    /// Paints the key help in the middle of `a`; a click into it does nothing, one outside closes it.
    pub(super) fn paint_keys(&mut self, a: Rect, pt: &mut Painter, prefs: &Prefs) {
        let rows = rows(prefs);
        let per_column = rows.len().div_ceil(COLUMNS);
        // One more row for the mouse line below the columns.
        let r = self.panel_frame(a, prefs, pt, (per_column + 1, t("plat.keys_title")), PANEL_W);
        self.hits.panel.set(Vec::new());
        let Plate { text, dim, .. } = prefs.plate;
        let column_w = (r.width() - 2.0 * PAD) / COLUMNS as f32;
        for (i, row) in rows.iter().enumerate() {
            let (column, line) = (i / per_column, i % per_column);
            let x = r.left() + PAD + column as f32 * column_w;
            let y = r.top() + ROW * (FIRST_ROW + line as f32);
            pt.text(v2(x + KEYS_W, y), Align::Right, &row.keys, Size::Small, text);
            pt.text(v2(x + KEYS_W + GAP, y), Align::Left, row.does, Size::Small, dim);
        }
        let y = r.top() + ROW * (FIRST_ROW + per_column as f32 + 0.4);
        pt.text(v2(r.center().x, y), Align::Center, t("plat.hint_click"), Size::Small, dim);
    }
}
