//! The terminal area of a tab: a strip with the tab's shells (switch, close, add, arrange, reorder by dragging a
//! pill onto another, or up into the tab bar to make it a shell tab) above the active shell.
//! The shell gets the keyboard focus when clicked and gives it up when the user clicks elsewhere in the window.
//! What the user asks for goes to the window as an [`AreaAction`] (it owns the tabs and the menus).

use super::session::TermSessionId;
use super::tab::{ShellIx, TabTerminals};
use crate::widgets::Tooltip;
use crate::widgets::drag::DragLabel;
use filemar_core::settings::TerminalPlacement;
use filemar_i18n::t;
use filemar_ui_base::theme::look::{Dress as _, DressControl as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, AppContext as _, Div, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, SharedString, Stateful, StatefulInteractiveElement as _, StyleRefinement,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// What the user asked for in the terminal area; the window carries it out.
pub(crate) enum AreaAction {
    Activate(ShellIx),
    Close(ShellIx),
    /// The shell takes the place of the shell it was dropped onto (the others close up behind it).
    Move {
        shell: TermSessionId,
        to: ShellIx,
    },
    /// A new shell of this kind (`None`: the default shell) in this tab.
    New(Option<filemar_core::launch::ShellId>),
    Hide,
    /// The shells move to the other placement.
    TogglePlacement,
    Place(TerminalPlacement),
    /// A context menu at this window position: for the view, a pill, or the "+" button.
    Menu(MenuKind, Point<Pixels>),
    /// The user pressed somewhere outside the area: the shell gives up the keyboard.
    Blur,
}

#[derive(Clone, Copy)]
pub(crate) enum MenuKind {
    View(ShellIx),
    Pill(ShellIx),
    Shells,
    /// Where the shells stand: below or right of the list.
    Place,
}

pub(crate) type OnAction = Rc<dyn Fn(AreaAction, &mut Window, &mut App)>;

/// A shell's pill being dragged. Among pills it lands only on those of its own tab's shells, so a pill dragged into
/// the other half of a split view stays where it is; dropped on the tab bar, its shell becomes a shell tab.
#[derive(Clone)]
pub(crate) struct PillDrag {
    shell: TermSessionId,
    from: ShellIx,
    title: SharedString,
}

impl PillDrag {
    /// The dragged shell.
    pub(crate) fn shell(&self) -> TermSessionId {
        self.shell
    }
}

/// The landing line on the pill at `to` for a pill dragged from `from`: right of it when the pill moves right,
/// left when it moves left (none on itself or on a pill of another tab, `own` false).
fn landing(style: StyleRefinement, own: bool, from: ShellIx, to: ShellIx, p: &Palette) -> StyleRefinement {
    match from.cmp(&to) {
        _ if !own => style,
        std::cmp::Ordering::Less => style.border_r_2().border_color(p.accent),
        std::cmp::Ordering::Greater => style.border_l_2().border_color(p.accent),
        std::cmp::Ordering::Equal => style,
    }
}

/// The terminal area of `terms` (strip and active shell), filling its parent. `focused`: the active shell has the
/// keyboard; `hide_tip`: tooltip of the hide button (with its shortcut).
pub(crate) fn show(
    terms: &TabTerminals,
    cx: &App,
    p: &'static Palette,
    focused: bool,
    hide_tip: SharedString,
    on: OnAction,
) -> AnyElement {
    // A shell tab with a single shell needs no strip: the tab itself names the shell (new shells: Shell menu).
    let strip = terms.shows_strip();
    let view = terms.active_session().map(|s| {
        let index = terms.active();
        let on = on.clone();
        div().flex_1().min_h_0().child(s.clone()).on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, w, cx| {
            on(AreaAction::Menu(MenuKind::View(index), e.position), w, cx)
        })
    });
    let on_out = on.clone();
    div()
        .size_full()
        .flex()
        .flex_col()
        .when(strip, |d| d.child(strip_bar(terms, cx, p, focused, hide_tip, &on)))
        .children(view)
        .on_mouse_down_out(move |_, w, cx| {
            if focused {
                on_out(AreaAction::Blur, w, cx);
            }
        })
        .into_any_element()
}

fn icon_button(id: impl Into<gpui::ElementId>, p: &Palette, size: f32) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .hover(|s| s.bg(mix(p.layer, p.text, 0.10)))
        .active(|s| s.bg(mix(p.layer, p.text, 0.05)))
}

/// The arrangement glyph: a frame split as `placement` places the terminals.
fn split_glyph(placement: TerminalPlacement, p: &Palette) -> Div {
    let frame = div().w(px(12.0)).h(px(10.0)).rounded(px(1.5)).border_1().border_color(p.text).flex();
    match placement {
        TerminalPlacement::Below => frame.flex_col().child(div().h(px(4.0)).border_b_1().border_color(p.text)),
        TerminalPlacement::Beside => frame.child(div().w(px(5.0)).border_r_1().border_color(p.text)),
    }
}

/// The strip: one pill per shell (title, close button), "+" for a new shell, arrangement buttons on the right.
fn strip_bar(
    terms: &TabTerminals,
    cx: &App,
    p: &'static Palette,
    focused: bool,
    hide_tip: SharedString,
    on: &OnAction,
) -> Div {
    let h = m::TERMINAL_STRIP_HEIGHT - 8.0;
    let mut pills = div().flex().flex_1().min_w_0().items_center().gap(px(4.0)).overflow_hidden();
    let shells: Rc<[TermSessionId]> = terms.sessions().iter().map(|s| s.read(cx).id()).collect();
    for (i, s) in terms.sessions_ix() {
        let session = s.read(cx);
        let (title, id) = (SharedString::from(session.shell().title()), session.id());
        let active = i == terms.active();
        let group: SharedString = format!("terminal_pill{id}").into();
        let close = {
            let on = on.clone();
            icon_button(("terminal_pill_close", id.get()), p, h * 0.8)
                .when(!active, |d| d.invisible().group_hover(group.clone(), |s| s.visible()))
                .text_size(px(m::FONT_SMALL))
                .child("✕")
                .tooltip(Tooltip::text(t("common.close_shell")))
                .on_click(move |_, w, cx| {
                    cx.stop_propagation();
                    on(AreaAction::Close(i), w, cx)
                })
        };
        let (on_click, on_middle, on_menu, on_drop) = (on.clone(), on.clone(), on.clone(), on.clone());
        let drag = PillDrag { shell: id, from: i, title: title.clone() };
        let (over, dropped) = (shells.clone(), shells.clone());
        pills = pills.child(
            div()
                .id(("terminal_pill", id.get()))
                .group(group)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .h(px(h))
                .pl(px(m::TAB_PAD))
                .pr(px(4.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .dress_as(Part::Pill, State::toggle(active, true), p)
                .child(
                    div()
                        .max_w(px(m::TERMINAL_PILL_MAX_TEXT))
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(m::FONT_SMALL))
                        .child(title),
                )
                .child(close)
                .on_click(move |_, w, cx| on_click(AreaAction::Activate(i), w, cx))
                .on_mouse_up(MouseButton::Middle, move |_, w, cx| on_middle(AreaAction::Close(i), w, cx))
                .on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, w, cx| {
                    on_menu(AreaAction::Menu(MenuKind::Pill(i), e.position), w, cx)
                })
                .on_drag(drag, move |d: &PillDrag, _, _, cx| cx.new(|_| DragLabel { name: d.title.clone(), p }))
                .drag_over::<PillDrag>(move |style, d, _, _| landing(style, over.contains(&d.shell), d.from, i, p))
                .on_drop(move |d: &PillDrag, w, cx| {
                    if dropped.contains(&d.shell) {
                        on_drop(AreaAction::Move { shell: d.shell, to: i }, w, cx)
                    }
                }),
        );
    }
    let (on_new, on_shells) = (on.clone(), on.clone());
    pills = pills.child(
        icon_button("terminal_new", p, h)
            .child("+")
            .tooltip(Tooltip::text(t("terminal.new_shell_right_click")))
            .on_click(move |_, w, cx| on_new(AreaAction::New(None), w, cx))
            .on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, w, cx| {
                on_shells(AreaAction::Menu(MenuKind::Shells, e.position), w, cx)
            }),
    );
    let mut right = div().flex().flex_none().items_center().gap(px(2.0));
    if !terms.shell_tab() {
        let tip = match terms.placement() {
            TerminalPlacement::Below => t("terminal.beside_list_right_click"),
            TerminalPlacement::Beside => t("terminal.below_list_right_click"),
        };
        let (on_below, on_place, on_hide) = (on.clone(), on.clone(), on.clone());
        right = right
            .child(
                icon_button("terminal_arrange", p, h)
                    .child(split_glyph(terms.placement().other(), p))
                    .tooltip(Tooltip::text(tip))
                    .on_click(move |_, w, cx| on_below(AreaAction::TogglePlacement, w, cx))
                    .on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, w, cx| {
                        on_place(AreaAction::Menu(MenuKind::Place, e.position), w, cx)
                    }),
            )
            .child(
                icon_button("terminal_hide", p, h)
                    .child("⌄")
                    .tooltip(Tooltip::text(hide_tip))
                    .on_click(move |_, w, cx| on_hide(AreaAction::Hide, w, cx)),
            );
    }
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.0))
        .h(px(m::TERMINAL_STRIP_HEIGHT))
        .px(px(6.0))
        .border_t_1()
        .dress(&p.surface(Part::Strip, State::Rest))
        .when(focused, |d| d.child(div().absolute().top_0().left_0().right_0().h(px(2.0)).bg(p.accent)))
        .child(pills)
        .child(right)
}
