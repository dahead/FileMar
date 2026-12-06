//! The details part of the properties dialog for one item: owner and group, Unix permissions (changeable with
//! check boxes), the Windows access list, the version resource and the Authenticode signature.

use super::rows::{PropertyField, row};
use crate::widgets::controls;
use crate::widgets::selectable::{self, Selectable};
use crate::widgets::{Tooltip, checkbox};
use filemar_i18n::t;
use filemar_platform::{Ace, FileDetails, Signature};
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    App, Div, Entity, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use std::rc::Rc;

/// The details; `on_mode` gets the permission bit the user flips (applied to the bits the item has by then, not to
/// the drawn ones: a second click before the first change is done keeps both).
pub(super) fn view(
    details: &FileDetails,
    error: Option<&str>,
    (selection, cx): (&Entity<Selectable<PropertyField>>, &App),
    p: &Palette,
    on_mode: impl Fn(u32, &mut App) + 'static,
) -> Div {
    let sel = |id: PropertyField, text: String| selectable::label(selection, id, text, p, cx);
    let mut out = div().flex().flex_col().gap(px(m::PROPERTIES_GAP));
    let has_rows = details.owner.is_some() || !details.version.is_empty() || details.signature.is_some();
    if has_rows {
        out = out.child(controls::separator(p).my(px(4.0)));
        if let Some(owner) = &details.owner {
            out = out.child(row(t("props.owner"), sel(PropertyField::Owner, owner.clone()), p));
        }
        if let Some(group) = &details.group {
            out = out.child(row(t("common.group"), sel(PropertyField::Group, group.clone()), p));
        }
        for (i, (field, value)) in details.version.iter().enumerate() {
            out = out.child(row(field.label(), sel(PropertyField::Version(i), value.clone()), p));
        }
        let signature = match &details.signature {
            Some(Signature::Valid(signer)) if signer.is_empty() => {
                Some((t("props.valid").to_owned(), Tone::Success.color(p)))
            }
            Some(Signature::Valid(signer)) => {
                Some((filemar_i18n::tf!("props.valid_signed", signer), Tone::Success.color(p)))
            }
            Some(Signature::Unsigned) => Some((t("props.not_signed").to_owned(), p.text_secondary)),
            Some(Signature::Invalid(reason)) => {
                Some((filemar_i18n::tf!("props.not_valid", reason.trim()), Tone::Error.color(p)))
            }
            None => None,
        };
        if let Some((text, color)) = signature {
            out = out.child(row(
                t("props.signature"),
                div().text_color(color).child(sel(PropertyField::Signature, text)),
                p,
            ));
        }
    }
    if let Some(mode) = details.mode {
        out = out.child(row(t("props.permissions"), permissions(mode, p, Rc::new(on_mode)), p).mt(px(4.0)));
        if let Some(e) = error {
            out = out.child(div().text_color(Tone::Error.color(p)).child(e.to_owned()));
        }
    }
    if !details.access.is_empty() {
        out = out.child(div().mt(px(4.0)).text_color(p.text_secondary).child(t("props.access")));
        let mut list = div().id("access").flex().flex_col().gap(px(4.0)).max_h(px(140.0)).overflow_y_scroll();
        for (i, entry) in details.access.iter().enumerate() {
            let rights = div().w(px(130.0)).flex_none().child(entry.rights.label());
            let rights = match entry.ace {
                Ace::Allow => rights.into_any_element(),
                Ace::Deny => rights
                    .id(("deny", i))
                    .text_color(Tone::Error.color(p))
                    .tooltip(Tooltip::text(t("props.denied")))
                    .into_any_element(),
            };
            let note = match (entry.ace, entry.inherited) {
                (Ace::Deny, _) => t("props.deny"),
                (Ace::Allow, true) => t("props.inherited"),
                (Ace::Allow, false) => "",
            };
            list = list.child(
                div()
                    .flex()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(entry.account.clone()),
                    )
                    .child(rights)
                    .child(div().w(px(70.0)).text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(note)),
            );
        }
        out = out.child(list);
    }
    out
}

/// Read / write / execute check boxes for owner, group and others, with `rwxr-xr-x (755)` below.
/// Called with the bit to flip.
type OnMode = Rc<dyn Fn(u32, &mut App)>;

fn permissions(mode: u32, p: &Palette, on_mode: OnMode) -> Div {
    // A compact grid beside the "Permissions" label: one narrow column for the class, one per right.
    let cell = |d: Div| d.w(px(m::PERMISSION_CELL)).flex_none();
    let mut head = div().flex().text_size(px(m::FONT_SMALL)).child(cell(div()));
    for title in [t("common.read"), t("common.write"), t("props.execute")] {
        head = head.child(cell(div()).text_color(p.text_secondary).child(title));
    }
    let mut grid = div().flex().flex_col().child(head);
    for (who, shift) in [(t("props.owner"), 6u32), (t("common.group"), 3), (t("props.others"), 0)] {
        let mut line = div().flex().items_center().h(px(m::PROPERTIES_ROW + 2.0)).child(cell(div()).child(who));
        for bit in [4u32, 2, 1] {
            let mask = bit << shift;
            let on = mode & mask != 0;
            let on_mode = on_mode.clone();
            let id = SharedString::from(format!("mode-{mask:o}"));
            line = line.child(cell(div()).child(checkbox(id, on, "", p).on_click(move |_, _, cx| on_mode(mask, cx))));
        }
        grid = grid.child(line);
    }
    let mut text = String::with_capacity(16);
    for shift in [6, 3, 0] {
        for (bit, c) in [(4, 'r'), (2, 'w'), (1, 'x')] {
            text.push(if mode & (bit << shift) != 0 { c } else { '-' });
        }
    }
    text.push_str(&format!("  ({:o})", mode & 0o7777));
    grid.child(div().text_size(px(m::FONT_MONO)).text_color(p.text_secondary).child(text))
}
