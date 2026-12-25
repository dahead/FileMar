//! The tab bar in the title bar: the layout of [`crate::tabs::bar`] turned into elements with their interaction –
//! activate on press, middle click and the close button close (the tabs keep their width while the pointer stays
//! over the bar), a press that moves becomes a drag, right click opens the tab or group menu, a click on a chip
//! collapses or expands its group, the wheel scrolls tabs that do not fit; "+" (right click: "New tab", "New shell
//! tab ▸") and "List all tabs" at the right end; a shell's pill dragged up onto the bar becomes a shell tab where
//! the gap opens. Functions over the workspace (the bar's state is its tabs'), called
//! through `with_part(workspace::at, …)`; every listener goes back the same way.

use super::Root;
use super::part::{MenuRequest, OwnTabs, WinCx, WindowRequest};
use super::workspace;
use super::workspace::Workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::glyphs::{self, Glyph, Way};
use crate::tabs::TabId;
use crate::tabs::bar::Spring;
use crate::tabs::drag::Pending;
use crate::tabs::geometry::{BarItemKey, Item, Kind, Strip};
use crate::tabs::menu::{Send, TabCmd};
use crate::tabs::paint;
use crate::tabs::{Half, Tabs};
use crate::terminal::area::PillDrag;
use crate::widgets::Tooltip;
use crate::window_list::{GroupCmd, OtherWindow, Windows};
use filemar_ui_base::anim;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_ui_base::theme::look::{Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, Context, DragMoveEvent, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _, TextRun, Window,
    div, point, prelude::FluentBuilder as _, px,
};
use gpui_popup_menu::MenuEntry;

/// Hovering a tab this long during a file drag shows it.
const SPRING_DELAY: f64 = 0.6;

/// Width of `text` at `size` in the UI font (`font`: the family, else the window's default).
pub(super) fn text_width(window: &Window, font: Option<&SharedString>, text: &str, size: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let mut f = window.text_style().font();
    if let Some(family) = font {
        f.family = family.clone();
    }
    let run = TextRun {
        len: text.len(),
        font: f,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().shape_line(text.to_owned().into(), px(size), &[run], None).width)
}

/// The tab bar in `area` (window points, the title bar's [`super::title_bar::tab_area`]): tabs and "+" left, "List
/// all tabs" at the right end; `font`: the UI font's family.
pub(super) fn render(
    w: &mut Workspace,
    area: Strip,
    font: Option<SharedString>,
    p: &'static Palette,
    wcx: &mut WinCx<'_, '_, OwnTabs>,
) -> AnyElement {
    let popup_open = wcx.read.popup_open();
    let (window, cx) = (&mut *wcx.window, &mut *wcx.cx);
    let settings = SettingsStore::read(cx);
    let dur = anim::duration(m::MOTION_MOVE, settings);
    let strip = Strip { right: area.right - m::NEW_TAB_BUTTON - 4.0, ..area };
    // A pill's gap outlives its drag when the drag ends outside the bar's drop target (released outside the window).
    if !cx.has_active_drag() {
        w.tabs.bar_mut().set_shell_pill(None);
    }
    let (bar, tabs, splits) = w.tabs.bar_with();
    bar.layout(tabs, splits, strip, anim::now(), dur, &mut |g, count| {
        let label = paint::chip_label(g, count);
        paint::chip_width(label.map(|label| text_width(window, font.as_ref(), &label, m::FONT_SMALL)))
    });
    // A drag moves with the pointer's events; only tabs sliding aside need frames of their own.
    if w.tabs.bar().animating() {
        anim::request_frame(window, cx);
    }
    let clip_right = strip.right - m::NEW_TAB_BUTTON - 4.0;
    let height = area.bottom - area.top;
    let mut clip = div()
        .id("tab_strip")
        .absolute()
        .left(px(strip.left))
        .top(px(area.top))
        .w(px((clip_right - strip.left).max(0.0)))
        .h(px(height))
        .overflow_hidden()
        .on_hover(cx.listener(|root, hovered: &bool, window, cx| {
            let hovered = *hovered;
            root.with_part(workspace::at, window, cx, |w, wcx| {
                if !hovered {
                    // The tabs take their natural width again once the pointer leaves the bar.
                    w.tabs.bar_mut().pointer_left();
                }
                wcx.cx.notify();
            });
        }))
        .on_scroll(cx.listener(|root, e: &gpui::ScrollEvent, window, cx| {
            let d = e.delta.pixel_delta(px(m::LIST_ROW_HEIGHT));
            root.with_part(workspace::at, window, cx, |w, wcx| {
                if w.tabs.bar_mut().scroll_by(f32::from(d.x + d.y)) {
                    wcx.cx.notify();
                }
            });
        }));
    let tabs = &w.tabs;
    let items = &tabs.bar().frame().items;
    // The shared containers of split views lie behind their handles and halves.
    for (x0, x1) in pair_spans(items) {
        let w = x1 - x0;
        let container = paint::pair_container(w, height - m::TAB_TOP_GAP, p);
        clip = clip.child(div().absolute().left(px(x0 - strip.left)).top(px(m::TAB_TOP_GAP)).child(container));
    }
    for (n, item) in items.iter().enumerate() {
        if item.w < 1.0 {
            continue;
        }
        // No separator inside a split view's container, nor at its edge.
        let next_plain = items
            .get(n + 1)
            .is_some_and(|x| matches!(x.kind, Kind::Tab(j) if j != tabs.strip().active() && !in_split(tabs, j)))
            && matches!(item.kind, Kind::Tab(i) if !in_split(tabs, i));
        let el = match item.kind {
            Kind::Chip(g) => chip_element(tabs, popup_open, item, g, height, p, cx),
            Kind::Tab(i) => {
                let look = BarLook { popup_open, font: font.as_ref(), height, p };
                tab_element(tabs, &look, item, i, next_plain, window, cx)
            }
            Kind::Pair(left) => pair_element(tabs, popup_open, item, left, height, p, cx),
        };
        clip = clip.child(div().absolute().left(px(item.x - strip.left)).top(px(m::TAB_TOP_GAP)).child(el));
    }
    for line in group_lines(tabs, items) {
        let (x0, x1, color) = line;
        clip = clip.children(paint::group_line(x0 - strip.left, x1 - strip.left, m::TAB_TOP_GAP, color));
    }
    let marker_x = tabs.bar().insertion_marker();
    if let Some(x) = marker_x {
        let marker = div().absolute().left(px(x - strip.left - 1.0)).top(px(m::TAB_TOP_GAP + 4.0));
        clip = clip.child(marker.w(px(2.0)).h(px(height - m::TAB_TOP_GAP - 8.0)).rounded(px(1.0)).bg(p.accent));
    }
    let mut end = items.iter().map(|i| i.x + i.w).fold(strip.left, f32::max);
    // "+" stays behind the gap of tabs dragged to the end.
    if let (Some(x), Some(d)) = (marker_x, tabs.bar().drag()) {
        end = end.max(x + d.width());
    }
    let new_x = (end + 4.0).min(strip.right - m::NEW_TAB_BUTTON);
    let button_top = area.top + m::TAB_TOP_GAP + (height - m::TAB_TOP_GAP - m::NEW_TAB_BUTTON) / 2.0;
    let strip_ink = p.surface(Part::StripButton, State::Rest).ink_or(p.text_secondary);
    let new_tab = paint::bar_button("new_tab", p)
        .absolute()
        .left(px(new_x))
        .top(px(button_top))
        .tooltip(Tooltip::text(crate::commands::Command::get(crate::commands::Cmd::NewTab).tooltip(cx)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|root, _, window, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| w.tab_cmd(TabCmd::NewTab, wcx))
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|root, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let shells = super::menu_extras::new_shell_tab_entry(root.win_read(), &cx.entity(), cx);
                root.with_part(workspace::at, window, cx, |w, wcx| {
                    open_menu(w, e.position, wcx, |_, _, send, cx| crate::tabs::menu::new_tab_menu(send, shells, cx))
                });
            }),
        )
        .child(glyphs::glyph(Glyph::Plus, 14.0, strip_ink));
    let list = paint::bar_button("tab_list", p)
        .absolute()
        .left(px(area.right - m::NEW_TAB_BUTTON))
        .top(px(button_top))
        .tooltip(Tooltip::text(crate::commands::Command::get(crate::commands::Cmd::ListAllTabs).tooltip(cx)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|root, _, window, cx| root.with_part(workspace::at, window, cx, Workspace::tab_list)))
        .child(glyphs::arrow(Way::Down, 12.0, strip_ink, p));
    div()
        .absolute()
        .inset_0()
        .child(clip)
        .child(new_tab)
        .child(list)
        // A shell's pill dragged up from a tab's shells: a gap where it would land; dropped, it becomes a shell tab.
        .on_drag_move::<PillDrag>(cx.listener(|root, e: &DragMoveEvent<PillDrag>, window, cx| {
            let over = e.bounds.contains(&e.event.position).then_some(f32::from(e.event.position.x));
            root.with_part(workspace::at, window, cx, |w, wcx| {
                if w.tabs.bar_mut().set_shell_pill(over) {
                    wcx.cx.notify();
                }
            });
        }))
        .on_drop(cx.listener(|root, d: &PillDrag, window, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| w.shells().pill_to_tab(d.shell(), wcx));
        }))
        .into_any_element()
}

/// What a tab is drawn with besides its own state.
struct BarLook<'a> {
    popup_open: bool,
    font: Option<&'a SharedString>,
    height: f32,
    p: &'static Palette,
}

/// Opens the tab bar's menu that `build` makes (from the tabs, the other windows and the tab commands' sender) at
/// `at`.
fn open_menu(
    w: &Workspace,
    at: Point<Pixels>,
    wcx: &mut WinCx<'_, '_, OwnTabs>,
    build: impl FnOnce(&Tabs, &[OtherWindow], &Send, &App) -> Vec<MenuEntry>,
) {
    let others = Windows::others_with_peers(wcx.read.id(), wcx.cx);
    let send = super::workspace::tab_sender(wcx.cx);
    let entries = build(&w.tabs, &others, &send, wcx.cx);
    wcx.request(WindowRequest::Menu(MenuRequest::Entries(entries, at, None)));
}

/// Opens the context menu of tab `i` at `at`.
fn open_tab_menu(w: &Workspace, i: usize, at: Point<Pixels>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
    let shells = super::menu_extras::new_shell_tab_entry(wcx.read.over(&w.tabs), &wcx.cx.entity(), wcx.cx);
    open_menu(w, at, wcx, |tabs, others, send, cx| crate::tabs::menu::tab_menu(tabs, i, others, send, shells, cx));
}

/// The handle of the split view whose left half is tab `left`: a click shows the pair (or, when it is shown,
/// switches the focus to its other half), a drag moves it (also
/// into or out of a group and to another window), right click opens the menu of its focused half.
fn pair_element(
    tabs: &Tabs,
    popup_open: bool,
    item: &Item,
    left: usize,
    height: f32,
    p: &'static Palette,
    cx: &mut Context<Root>,
) -> AnyElement {
    let Some((_, right)) = tabs.splits().pair_of(tabs.strip().tabs(), left) else {
        return div().into_any_element();
    };
    let (left_id, right_id) = (tabs.strip().tabs()[left].id(), tabs.strip().tabs()[right].id());
    let key = item.key;
    let dragging = tabs.bar().drag().is_some();
    let hovered = !dragging && tabs.bar().hovered() == Some(key);
    let shown = Half::of(tabs.strip().active(), (left, right));
    let grab_x = item.x;
    let width = tabs.bar().tabs_width(tabs.strip(), tabs.splits(), &[left_id, right_id]);
    let tip = crate::commands::Command::get(crate::commands::Cmd::SplitView).text();
    let handle = paint::pair_handle(item.w, height - m::TAB_TOP_GAP, shown, paint::pair_ink(hovered, p))
        .id(key)
        .when(!dragging && !popup_open, |d| d.tooltip(Tooltip::text(tip)))
        .on_hover(cx.listener(move |root, over: &bool, window, cx| hover(root, key, *over, window, cx)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let origin = point(f32::from(e.position.x), f32::from(e.position.y));
                let grab = point(origin.x - grab_x, origin.y - m::TAB_TOP_GAP);
                root.with_part(workspace::at, window, cx, |w, wcx| {
                    let ids = vec![left_id, right_id];
                    w.tabs.bar_mut().press(Pending { ids, group: None, origin, grab, width, shown_before: None });
                    // Shows the pair; a click on the handle of the shown pair switches the focused half.
                    let active = w.tabs.strip().active_tab().id();
                    let shown = active == left_id || active == right_id;
                    w.tabs.bar_mut().set_suppress_click(!shown);
                    if !shown {
                        w.tab_cmd(TabCmd::Activate(left_id), wcx);
                    }
                });
            }),
        )
        .on_click(cx.listener(move |root, _, window, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| {
                if w.tabs.bar_mut().take_suppress_click() {
                    return;
                }
                let active = w.tabs.strip().active_tab().id();
                let other = if active == left_id { right_id } else { left_id };
                w.tab_cmd(TabCmd::Activate(other), wcx);
            });
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                root.with_part(workspace::at, window, cx, |w, wcx| {
                    let active = w.tabs.strip().active_tab().id();
                    let id = if active == right_id { right_id } else { left_id };
                    let Some(i) = w.tabs.strip().position_of(id) else { return };
                    open_tab_menu(w, i, e.position, wcx);
                });
            }),
        );
    super::tab_drag_out::system_drag(handle, cx).into_any_element()
}

fn tab_element(
    tabs: &Tabs,
    look: &BarLook<'_>,
    item: &Item,
    i: usize,
    next_plain: bool,
    window: &mut Window,
    cx: &mut Context<Root>,
) -> AnyElement {
    let (height, p) = (look.height, look.p);
    let tab = &tabs.strip().tabs()[i];
    let folder = paint::folder_color(tab, SettingsStore::read(cx));
    let just_began = tab.just_began_loading(cx);
    if just_began {
        // Painted again until the load is over or long enough to be shown.
        filemar_ui_base::anim::request_frame(window, cx);
    }
    let icon = paint::TabIcon::of(tab, tab.is_loading(cx) && !just_began, || {
        super::sidebar::cached_shown_icon(tab.place(), folder, m::ICON_SMALL, window, cx).1
    });
    let id = tab.id();
    let active = i == tabs.strip().active();
    let dragging = tabs.bar().drag().is_some();
    let hovered = !dragging && tabs.bar().hovered() == Some(BarItemKey::Tab(id));
    let h = height - m::TAB_TOP_GAP;
    let form = p.look.sizes().tab;
    let show_close = !tab.pinned() && !dragging && (active || hovered) && (active || item.w >= m::TAB_CLOSE_MIN_WIDTH);
    let end = if show_close { m::TAB_CLOSE_SIZE } else { 0.0 };
    let title = tab.title(cx);
    let title = match tab.shows_full_path(cx) && !tab.pinned() {
        true => {
            let room = item.w - 2.0 * (m::TAB_PAD + form.beside()) - m::ICON_SMALL - m::ICON_GAP - end;
            let weight = if active { p.look.sizes().titles.front_tab } else { gpui::FontWeight::NORMAL };
            crate::tabs::title::fit_path(window, look.font, weight, &title, room).map_or(title, Into::into)
        }
        false => title,
    };
    let tab_look = paint::TabLook {
        active,
        highlight: paint::TabHighlight::of(tabs.bar().frame().onto == Some(id), active, hovered),
        group: tabs.strip().group_of(i).map(|g| g.color.to_rgba()),
        separator: form.parted() && !active && !hovered && next_plain,
        icon,
        title: title.into_owned().into(),
        end,
    };
    let settings = SettingsStore::read(cx);
    let body = paint::tab(tab, tab_look, item.w, h, p, settings);
    let close = show_close.then(|| {
        paint::close_button(p)
            .id(("tab_close", id.get()))
            .absolute()
            .right(px(form.beside()))
            .top(px((h - m::TAB_CLOSE_SIZE) / 2.0 + form.drop()))
            .hover(|s| s.bg(filemar_ui_base::theme::mix(p.layer, p.text, 0.14)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |root, _, window, cx| {
                root.with_part(workspace::at, window, cx, |w, wcx| close_by_pointer(w, id, wcx))
            }))
    });
    let grab_x = item.x;
    let width = tabs.bar().tab_width(tab.pin());
    let mut el = body
        .id(BarItemKey::Tab(id))
        .on_hover(cx.listener(move |root, over: &bool, window, cx| hover(root, BarItemKey::Tab(id), *over, window, cx)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let origin = point(f32::from(e.position.x), f32::from(e.position.y));
                let grab = point(origin.x - grab_x, origin.y - m::TAB_TOP_GAP);
                root.with_part(workspace::at, window, cx, |w, wcx| {
                    if w.tabs.strip().position_of(id).is_none() {
                        return;
                    }
                    let shown_before = Some(w.tabs.strip().active_tab().id());
                    let ids = vec![id];
                    w.tabs.bar_mut().press(Pending { ids, group: None, origin, grab, width, shown_before });
                    w.tab_cmd(TabCmd::Activate(id), wcx);
                });
            }),
        )
        .on_mouse_up(
            MouseButton::Middle,
            cx.listener(move |root, _, window, cx| {
                root.with_part(workspace::at, window, cx, |w, wcx| close_by_pointer(w, id, wcx))
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                root.with_part(workspace::at, window, cx, |w, wcx| {
                    let Some(i) = w.tabs.strip().position_of(id) else { return };
                    open_tab_menu(w, i, e.position, wcx);
                });
            }),
        )
        .children(close);
    el = super::tab_drag_out::system_drag(el, cx);
    // The tooltip is the tab's full path; none over a drag or an open menu.
    if !dragging && !look.popup_open && !cx.has_active_drag() {
        // Built when shown, not on every render of every tab.
        let root = cx.weak_entity();
        el = el.tooltip(move |window, cx| {
            let path = root.upgrade().and_then(|root| {
                let tab = root.read(cx).workspace.tabs.strip().tabs().iter().find(|t| t.id() == id)?;
                let saved = &SettingsStore::read(cx).search.saved_searches;
                Some(tab.place().address(saved).into_owned())
            });
            Tooltip::text(path.unwrap_or_default())(window, cx)
        });
    }
    // Files dropped on a tab go into its folder; hovering it a moment during a file drag shows it.
    let el = el
        .on_drag_move::<crate::drop::FileDrag>(cx.listener(
            move |root, e: &DragMoveEvent<crate::drop::FileDrag>, window, cx| {
                let inside = e.bounds.contains(&e.event.position);
                root.with_part(workspace::at, window, cx, |w, wcx| spring_over(w, id, inside, wcx));
            },
        ))
        .on_drag_move::<gpui::ExternalPaths>(cx.listener(
            move |root, e: &DragMoveEvent<gpui::ExternalPaths>, window, cx| {
                let inside = e.bounds.contains(&e.event.position);
                root.with_part(workspace::at, window, cx, |w, wcx| spring_over(w, id, inside, wcx));
            },
        ));
    let folder = tab.drop_folder().cloned();
    crate::drop::target(el, folder, filemar_ui_base::theme::mix(p.window, p.accent, 0.25)).into_any_element()
}

fn chip_element(
    tabs: &Tabs,
    popup_open: bool,
    item: &Item,
    g: usize,
    height: f32,
    p: &Palette,
    cx: &mut Context<Root>,
) -> AnyElement {
    let group = &tabs.strip().groups().all()[g];
    let gid = group.id;
    let count = tabs.strip().group_span(&gid).len();
    let dragging = tabs.bar().drag().is_some();
    let key = item.key;
    let hovered = !dragging && tabs.bar().hovered() == Some(key);
    let name = group.label();
    let tip = filemar_i18n::tn!("tabs.group_tab_count", count, name, count);
    let width = item.w
        + if group.collapsed {
            0.0
        } else {
            tabs.bar().tabs_width(tabs.strip(), tabs.splits(), &tabs.strip().group_tab_ids(&gid))
        };
    let grab_x = item.x;
    let (toggle_id, menu_id, drag_id) = (gid, gid, gid);
    let chip = paint::chip(group, count, hovered, item.w, height - m::TAB_TOP_GAP, p)
        .id(key)
        // No tooltip over a drag or the chip's open menu.
        .when(!dragging && !popup_open, |d| d.tooltip(Tooltip::text(tip)))
        .on_hover(cx.listener(move |root, over: &bool, window, cx| hover(root, key, *over, window, cx)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let origin = point(f32::from(e.position.x), f32::from(e.position.y));
                let grab = point(origin.x - grab_x, origin.y - m::TAB_TOP_GAP);
                root.with_part(workspace::at, window, cx, |w, _| {
                    // A fresh press: only a drag that starts from it suppresses its click.
                    w.tabs.bar_mut().set_suppress_click(false);
                    let ids = w.tabs.strip().group_tab_ids(&drag_id);
                    let group = Some(drag_id);
                    w.tabs.bar_mut().press(Pending { ids, group, origin, grab, width, shown_before: None });
                });
            }),
        )
        .on_click(cx.listener(move |root, _, window, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| {
                if !w.tabs.bar_mut().take_suppress_click() {
                    w.tab_cmd(TabCmd::Group(GroupCmd::Toggle(toggle_id)), wcx);
                }
            });
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                root.with_part(workspace::at, window, cx, |w, wcx| {
                    open_menu(w, e.position, wcx, |tabs, others, send, cx| {
                        crate::tabs::menu::group_menu(tabs, &menu_id, others, send, cx)
                    });
                });
            }),
        );
    super::tab_drag_out::system_drag(chip, cx).into_any_element()
}

/// A file drag moved; `inside`: over tab `id`. Hovering a tab [`SPRING_DELAY`] shows it ("spring-loaded").
fn spring_over(w: &mut Workspace, id: TabId, inside: bool, wcx: &mut WinCx<'_, '_, OwnTabs>) {
    let bar = w.tabs.bar_mut();
    let over_it = bar.spring().is_some_and(|s| s.tab == id);
    if !inside || over_it {
        if !inside && over_it {
            bar.set_spring(None);
        }
        return;
    }
    let since = anim::now();
    let spring = Spring { tab: id, since };
    bar.set_spring(Some(spring));
    wcx.cx
        .spawn_in(wcx.window, async move |root, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs_f64(SPRING_DELAY)).await;
            let _ = root.update_in(cx, |root, window, cx| {
                root.with_part(workspace::at, window, cx, |w, wcx| {
                    // Still over the same tab, and the drag still runs.
                    if w.tabs.bar().spring() != Some(spring) || !wcx.cx.has_active_drag() {
                        return;
                    }
                    w.tabs.bar_mut().set_spring(None);
                    if let Some(i) = w.tabs.strip().position_of(id).filter(|&i| i != w.tabs.strip().active()) {
                        w.activate(i, wcx);
                    }
                })
            });
        })
        .detach();
}

/// Closes tab `id` with the pointer (close button, middle click): the tabs keep their width while the pointer
/// stays over the bar, so the next close button lands under it.
fn close_by_pointer(w: &mut Workspace, id: TabId, wcx: &mut WinCx<'_, '_, OwnTabs>) {
    if w.tabs.strip().position_of(id).is_none() {
        return;
    }
    w.tabs.bar_mut().freeze_width();
    w.tab_cmd(TabCmd::Close(id), wcx);
}

/// The colored line over each group's chip and members: (x0, x1, color) in window points.
fn group_lines(tabs: &Tabs, items: &[Item]) -> Vec<(f32, f32, gpui::Rgba)> {
    let mut lines = Vec::new();
    let mut i = 0;
    while i < items.len() {
        let Kind::Chip(g) = items[i].kind else {
            i += 1;
            continue;
        };
        let gid = &tabs.strip().groups().all()[g].id;
        let x0 = items[i].x;
        let mut x1 = items[i].x + items[i].w - m::GROUP_CHIP_MARGIN;
        i += 1;
        while i < items.len()
            && matches!(items[i].kind, Kind::Tab(t) | Kind::Pair(t) if tabs.strip().tabs()[t].group() == Some(gid))
        {
            x1 = x1.max(items[i].x + items[i].w);
            i += 1;
        }
        lines.push((x0, x1, tabs.strip().groups().all()[g].color.to_rgba()));
    }
    lines
}

/// Tab `i` is a half of a split view (no separator at its edges).
fn in_split(tabs: &Tabs, i: usize) -> bool {
    tabs.splits().partner(tabs.strip().tabs(), i).is_some()
}

/// The pointer is over the bar's item `key` (a tab's id, a chip's or split handle's key) or left it.
fn hover(root: &mut Root, key: BarItemKey, over: bool, window: &mut Window, cx: &mut Context<Root>) {
    root.with_part(workspace::at, window, cx, |w, wcx| {
        if w.tabs.bar_mut().hover(key, over) {
            wcx.cx.notify();
        }
    });
}

/// Where the containers of split views stand: (x0, x1) from each handle to the end of its right half, window points.
fn pair_spans(items: &[Item]) -> Vec<(f32, f32)> {
    let mut spans = Vec::new();
    for (n, item) in items.iter().enumerate() {
        if matches!(item.kind, Kind::Pair(_)) && item.w >= 1.0 {
            let end = items[n + 1..].iter().take(2).map(|t| t.x + t.w).fold(item.x + item.w, f32::max);
            spans.push((item.x, end));
        }
    }
    spans
}
