//! The batch rename dialog's small icons, drawn from boxes and short texts so they need no image: the switches of a
//! replacement rule (regular expression, match case, every match), the part of a name (name and extension as two
//! boxes, filled where it applies), the case changes and the counter.

use filemar_fs::rename::{CaseChange, Scope};
use filemar_ui_base::theme::metrics as m;
use gpui::{AnyElement, FontWeight, IntoElement as _, ParentElement as _, Rgba, Styled as _, div, px};

/// A switch of a replacement rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RuleSwitch {
    Regex,
    MatchCase,
    EveryMatch,
}

/// A short text as an icon.
fn letters(text: &'static str, color: Rgba) -> AnyElement {
    div()
        .text_size(px(m::FONT_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .child(text)
        .into_any_element()
}

pub(super) fn switch(s: RuleSwitch, color: Rgba) -> AnyElement {
    match s {
        RuleSwitch::Regex => letters(".*", color),
        RuleSwitch::MatchCase => letters("Aa", color),
        // Three marks in a row: every match, not only the first.
        RuleSwitch::EveryMatch => div()
            .flex()
            .items_end()
            .gap(px(2.0))
            .children((0..3).map(|_| div().w(px(4.0)).h(px(4.0)).rounded(px(1.0)).bg(color)))
            .into_any_element(),
    }
}

/// The name as a wide box and the extension as a narrow one; the part(s) `scope` covers are filled.
pub(super) fn scope(scope: Scope, color: Rgba) -> AnyElement {
    let (name, ext) = match scope {
        Scope::NameOnly => (true, false),
        Scope::ExtensionOnly => (false, true),
        Scope::NameAndExtension => (true, true),
    };
    let part = |width: f32, filled: bool| {
        let b = div().w(px(width)).h(px(9.0)).rounded(px(1.5)).border_1().border_color(color);
        if filled { b.bg(color) } else { b }
    };
    div().flex().items_center().gap(px(2.0)).child(part(11.0, name)).child(part(6.0, ext)).into_any_element()
}

pub(super) fn case(case: CaseChange, color: Rgba) -> AnyElement {
    match case {
        CaseChange::Unchanged => letters("–", color),
        CaseChange::Lower => letters("ab", color),
        CaseChange::Upper => letters("AB", color),
        CaseChange::Title => letters("Ab", color),
    }
}

/// What a counter field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CounterPart {
    Start,
    Digits,
}

pub(super) fn counter(part: CounterPart, color: Rgba) -> AnyElement {
    match part {
        CounterPart::Start => letters("#", color),
        CounterPart::Digits => letters("00", color),
    }
}
