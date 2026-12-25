//! The line of an empty list section in the navigation pane: a click on "+ New saved search …" or "+ New tag …"
//! creates the first entry, the empty favorites say how folders get there.

use super::Root;
use crate::commands::{Cmd, Command};
use crate::glyphs::{self, Glyph};
use crate::sidebar::Section;
use filemar_i18n::t;
use filemar_ui_base::surface::{Ground, Pick, Role, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

/// The line of `section` while it has no entry (`index`: its place in the pane's entries).
pub(super) fn empty_section_row(
    section: Section,
    index: usize,
    zoom: f32,
    p: &'static Palette,
    cx: &mut Context<Root>,
) -> AnyElement {
    let cmd = match section {
        Section::SavedSearches => Some(Cmd::NewSavedSearch),
        Section::Tags => Some(Cmd::NewTag),
        _ => None,
    };
    let text = cmd.map_or_else(|| t("sidebar.no_favorites"), |cmd| Command::get(cmd).text());
    let icon_size = m::ICON_SMALL * zoom;
    // Laid out like a row (expander slot, icon, name), so the text lines up with the names of other sections.
    let row = div()
        .id(("side_empty", index))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(m::ICON_GAP * zoom))
        .h(px((m::SIDEBAR_ROW_HEIGHT - 2.0) * zoom))
        .mx(px(4.0))
        .my(px(1.0))
        .pl(px(2.0))
        .pr(px(6.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .text_color(p.text_secondary)
        .child(div().flex_none().size(px(12.0 * zoom)));
    let Some(cmd) = cmd else {
        let row = row.child(div().flex_none().size(px(icon_size))).child(div().truncate().child(text));
        return match section {
            // Folders and files dropped on the line become the first favorites.
            Section::Favorites => super::side_drag::favorites_end(row, p).into_any_element(),
            _ => row.into_any_element(),
        };
    };
    let hovered = p.surface(Role::Row(Ground::Content, Pick::Unpicked), State::Hovered);
    row.cursor_pointer()
        .hover(|s| hovered.tint(s).text_color(p.text))
        .child(glyphs::glyph(Glyph::Plus, icon_size, p.text_secondary))
        .child(div().truncate().child(text))
        .on_click(cx.listener(move |root, _, window, cx| root.run_command(cmd, window, cx)))
        .into_any_element()
}
