//! The rows of the properties dialog's grids: a label column with the value beside it, and the value rows the
//! summary and the item pages share (drive space, times, sizes, tags).

use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls;
use crate::widgets::selectable::{self, Selectable};
use filemar_core::tags::ItemTags;
use filemar_fs::listing::ItemMeta;
use filemar_fs::tags::TagId;
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::format;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{Div, IntoElement, ParentElement as _, Styled as _, div, px};

/// The values of the properties dialog that can be selected and copied: each label of its [`Selectable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PropertyField {
    Location,
    Type,
    Path,
    LinkTarget,
    Size,
    SizeOnDisk,
    Contains,
    Unreadable,
    Capacity,
    Used,
    Free,
    Created,
    Modified,
    Accessed,
    Changed,
    Owner,
    Group,
    /// The `n`th field of the version resource.
    Version(usize),
    Signature,
    Hash,
}

/// One row of a properties grid: secondary label in a fixed column, the value beside it.
pub(super) fn row(label: &str, value: impl IntoElement, p: &Palette) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(12.0))
        .min_h(px(m::PROPERTIES_ROW))
        .child(div().flex_none().w(px(m::PROPERTIES_LABEL_WIDTH)).text_color(p.text_secondary).child(label.to_owned()))
        .child(div().flex_1().min_w_0().overflow_hidden().child(value))
}

/// A drive: capacity, used and free space with a bar of how full it is ("…" until read).
pub(super) fn space_rows(
    grid: Div,
    space: Option<filemar_platform::DiskSpace>,
    selection: &gpui::Entity<Selectable<PropertyField>>,
    p: &Palette,
    cx: &gpui::App,
) -> Div {
    let Some(space) = space else {
        return grid.child(row(t("props.capacity"), "…", p));
    };
    let used = space.total.saturating_sub(space.free);
    let mut text = String::new();
    let mut grid = grid;
    for (id, label, bytes) in [
        (PropertyField::Capacity, tr_mark!("props.capacity"), space.total),
        (PropertyField::Used, tr_mark!("props.used_space"), used),
        (PropertyField::Free, tr_mark!("props.free_space"), space.free),
    ] {
        size_text(bytes, &mut text);
        grid = grid.child(row(t(label), selectable::label(selection, id, text.clone(), p, cx), p));
    }
    let fraction = if space.total > 0 { used as f32 / space.total as f32 } else { 0.0 };
    grid.child(
        row("", controls::progress_bar(fraction, m::PROPERTIES_WIDTH - m::PROPERTIES_LABEL_WIDTH - 72.0, p), p)
            .items_center(),
    )
}

/// Created, Modified, Accessed and Changed; unknown times are left out.
pub(super) fn dates(
    mut grid: Div,
    meta: &ItemMeta,
    selection: &gpui::Entity<Selectable<PropertyField>>,
    p: &Palette,
    cx: &gpui::App,
) -> Div {
    let mut text = String::new();
    for (id, label, time) in [
        (PropertyField::Created, tr_mark!("props.created"), meta.created),
        (PropertyField::Modified, tr_mark!("props.modified"), meta.modified),
        (PropertyField::Accessed, tr_mark!("props.accessed"), meta.accessed),
        (PropertyField::Changed, tr_mark!("props.changed"), meta.changed),
    ] {
        format::date(time, &mut text);
        if !text.is_empty() {
            grid = grid.child(row(t(label), selectable::label(selection, id, text.clone(), p, cx), p));
        }
    }
    grid
}

/// "1.4 MB (1,468,006 bytes)".
pub(super) fn size_text(bytes: u64, out: &mut String) {
    out.clear();
    let (mut human, mut exact) = (String::new(), String::new());
    format::size_human(bytes, &mut human);
    format::thousands(bytes, &mut exact);
    out.push_str(&filemar_i18n::tf!("props.size_bytes", human, exact));
}

/// An item's tags, each with its color dot (gray for a tag not in the list), like the Tags column.
pub(super) fn tag_line(tags: &ItemTags, cx: &gpui::App) -> Div {
    let list = SettingsStore::read(cx).list.tags.clone().unwrap_or_default();
    let mut line = div().flex().flex_wrap().items_center().gap(px(10.0));
    for name in tags.names() {
        let color = list.color_of(&TagId::from(name.clone()));
        line = line.child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(div().size(px(m::TAG_DOT)).rounded_full().bg(color.to_rgba()))
                .child(name.to_string()),
        );
    }
    line
}
