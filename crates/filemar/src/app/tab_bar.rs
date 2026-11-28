//! The tab bar in the title bar: the layout of [`crate::tabs::bar`] turned into elements with their interaction –
//! activate on press, middle click and the close button close (the tabs keep their width while the pointer stays
//! over the bar), a press that moves becomes a drag (`tab_drag.rs`), right click opens the tab or group menu, a
//! click on a chip collapses or expands its group, the wheel scrolls tabs that do not fit; "+" and "List all tabs"
//! at the right end.

use super::Root;
use crate::anim;
use crate::glyphs::{self, Glyph};
use crate::shared::Shared;
use crate::tabs::bar::{self, Item, Kind, Strip};
use crate::tabs::drag::Pending;
use crate::tabs::menu::{TabCmd, group_label};
use crate::tabs::{list_menu, paint};
use crate::theme::{Palette, metrics as m};
use crate::widgets::Tooltip;
use crate::window_list::Windows;
use gpui::{
    AnyElement, Context, DragMoveEvent, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, TextRun, Window, div, point,
    prelude::FluentBuilder as _, px,
};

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

impl Root {
    /// The tab bar in `area` (window points): tabs and "+" left, "List all tabs" at the right end.
    pub(super) fn tab_bar(
        &mut self,
        area: Strip,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let settings = &Shared::get(cx).settings();
        let dur = anim::duration(m::MOTION_MOVE, settings);
        let strip = Strip { right: area.right - m::NEW_TAB_BUTTON - 4.0, ..area };
        let font = self.font.clone();
        bar::layout(&mut self.tabs, strip, anim::now(), dur, &mut |g, count| {
            let label = paint::chip_label(g, count);
            paint::chip_width(label.is_empty(), text_width(window, font.as_ref(), &label, m::FONT_SMALL))
        });
        // A drag moves with the pointer's events; only tabs sliding aside need frames of their own.
        if self.tabs.bar.animating {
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
            .on_hover(cx.listener(|root, hovered: &bool, _, cx| {
                root.tabs.bar.pointer_in = *hovered;
                if !*hovered {
                    // The tabs take their natural width again once the pointer leaves the bar.
                    root.tabs.bar.frozen_width = None;
                    root.tabs.bar.hovered = None;
                }
                cx.notify();
            }))
            .on_scroll_wheel(cx.listener(|root, e: &gpui::ScrollWheelEvent, _, cx| {
                if root.tabs.bar.drag.is_none() {
                    let d = e.delta.pixel_delta(px(m::LIST_ROW_HEIGHT));
                    root.tabs.bar.scroll -= f32::from(d.x + d.y);
                    cx.notify();
                }
            }));
        let items = std::mem::take(&mut self.tabs.bar.items);
        // The shared containers of split views lie behind their handles and halves.
        for (x0, x1) in pair_spans(&items) {
            let w = x1 - x0;
            let container = paint::pair_container(w, height - m::TAB_TOP_GAP, p);
            clip = clip.child(div().absolute().left(px(x0 - strip.left)).top(px(m::TAB_TOP_GAP)).child(container));
        }
        for (n, item) in items.iter().enumerate() {
            if item.w < 1.0 {
                continue;
            }
            // No separator inside a split view's container, nor at its edge.
            let next_plain = items.get(n + 1).is_some_and(
                |x| matches!(x.kind, Kind::Tab(j) if j != self.tabs.active && self.tabs.tabs[j].split.is_none()),
            ) && matches!(item.kind, Kind::Tab(i) if self.tabs.tabs[i].split.is_none());
            let el = match item.kind {
                Kind::Chip(g) => self.chip_element(item, g, height, cx),
                Kind::Tab(i) => self.tab_element(item, i, next_plain, height, p, window, cx),
                Kind::Pair(left) => self.pair_element(item, left, height, p, cx),
            };
            clip = clip.child(div().absolute().left(px(item.x - strip.left)).top(px(m::TAB_TOP_GAP)).child(el));
        }
        for line in self.group_lines(&items) {
            let (x0, x1, color) = line;
            clip = clip.children(paint::group_line(x0 - strip.left, x1 - strip.left, m::TAB_TOP_GAP, color));
        }
        if let Some(x) = self.insertion_marker() {
            let marker = div().absolute().left(px(x - strip.left - 1.0)).top(px(m::TAB_TOP_GAP + 4.0));
            clip = clip.child(marker.w(px(2.0)).h(px(height - m::TAB_TOP_GAP - 8.0)).rounded(px(1.0)).bg(p.accent));
        }
        let mut end = items.iter().map(|i| i.x + i.w).fold(strip.left, f32::max);
        // "+" stays behind the gap of tabs dragged to the end.
        if let (Some(x), Some(d)) = (self.insertion_marker(), self.tabs.bar.drag.as_ref()) {
            end = end.max(x + d.width);
        }
        self.tabs.bar.items = items;
        let new_x = (end + 4.0).min(strip.right - m::NEW_TAB_BUTTON);
        let button_top = area.top + m::TAB_TOP_GAP + (height - m::TAB_TOP_GAP - m::NEW_TAB_BUTTON) / 2.0;
        let new_tab = paint::bar_button("new_tab", p)
            .absolute()
            .left(px(new_x))
            .top(px(button_top))
            .tooltip(Tooltip::text(crate::nav::tooltip(
                filemar_i18n::t("common.new_tab"),
                crate::commands::Cmd::NewTab,
                cx,
            )))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, _, window, cx| root.tab_cmd(TabCmd::NewTab, window, cx)))
            .child(glyphs::glyph(Glyph::Plus, 14.0, p.text_secondary));
        let list = paint::bar_button("tab_list", p)
            .absolute()
            .left(px(area.right - m::NEW_TAB_BUTTON))
            .top(px(button_top))
            .tooltip(Tooltip::text(list_menu::tooltip(cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, _, window, cx| root.open_tab_list(window, cx)))
            .child(glyphs::glyph(Glyph::Down, 12.0, p.text_secondary));
        div().absolute().inset_0().child(clip).child(new_tab).child(list).into_any_element()
    }

    /// The handle of the split view whose left half is tab `left`: a click shows the pair (or, when it is shown,
    /// switches the focus to its other half), a drag moves it (also
    /// into or out of a group and to another window), right click opens the menu of its focused half.
    fn pair_element(
        &self,
        item: &Item,
        left: usize,
        height: f32,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((_, right)) = self.tabs.pair_of(left) else { return div().into_any_element() };
        let (left_id, right_id) = (self.tabs.tabs[left].id, self.tabs.tabs[right].id);
        let key = item.key;
        let dragging = self.tabs.bar.drag.is_some();
        let hovered = !dragging && self.tabs.bar.hovered == Some(key);
        let shown = [left, right].contains(&self.tabs.active).then_some(self.tabs.active == right);
        let grab_x = item.x;
        let width = bar::tabs_width(&self.tabs, &[left_id, right_id]);
        let tip = crate::commands::Command::get(crate::commands::Cmd::SplitView).text();
        let handle = paint::pair_handle(item.w, height - m::TAB_TOP_GAP, shown, hovered, p)
            .id(("pair", key))
            .when(!dragging && self.menu.is_none(), |d| d.tooltip(Tooltip::text(tip)))
            .on_hover(cx.listener(move |root, over: &bool, _, cx| {
                let now = if *over { Some(key) } else { root.tabs.bar.hovered.filter(|h| *h != key) };
                if root.tabs.bar.hovered != now {
                    root.tabs.bar.hovered = now;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let origin = point(f32::from(e.position.x), f32::from(e.position.y));
                    let grab = point(origin.x - grab_x, origin.y - m::TAB_TOP_GAP);
                    let ids = vec![left_id, right_id];
                    root.tabs.bar.pending = Some(Pending { ids, group: None, origin, grab, width, shown_before: None });
                    // Shows the pair; a click on the handle of the shown pair switches the focused half.
                    let active = root.tabs.active_tab().id;
                    let shown = active == left_id || active == right_id;
                    root.tabs.bar.suppress_click = !shown;
                    if !shown {
                        root.tab_cmd(TabCmd::Activate(left_id), window, cx);
                    }
                }),
            )
            .on_click(cx.listener(move |root, _, window, cx| {
                if std::mem::take(&mut root.tabs.bar.suppress_click) {
                    return;
                }
                let active = root.tabs.active_tab().id;
                let other = if active == left_id { right_id } else { left_id };
                root.tab_cmd(TabCmd::Activate(other), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let active = root.tabs.active_tab().id;
                    let id = if active == right_id { right_id } else { left_id };
                    let Some(i) = root.tabs.position_of(id) else { return };
                    let others = Windows::others_with_peers(&root.id, cx);
                    let send = root.tab_sender(cx);
                    let entries = crate::tabs::menu::tab_menu(&root.tabs, i, &others, &send, cx);
                    root.open_menu(entries, e.position, window, cx);
                }),
            );
        super::tab_drag_out::system_drag(handle, cx).into_any_element()
    }

    /// Opens the "List all tabs" menu under its button.
    pub(super) fn open_tab_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let send = self.tab_sender(cx);
        let entries = list_menu::entries(&self.tabs, &send, cx);
        let x = f32::from(window.viewport_size().width) - m::CAPTION_BUTTON_WIDTH * 3.0 - 320.0;
        self.open_menu(entries, point(px(x.max(0.0)), px(m::TITLE_BAR_HEIGHT)), window, cx);
        if let Some((menu, _, _)) = &self.menu {
            menu.update(cx, |menu, _| menu.set_size(px(320.0), Some(px(520.0))));
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
    )]
    fn tab_element(
        &self,
        item: &Item,
        i: usize,
        next_plain: bool,
        height: f32,
        p: &'static Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folder = paint::folder_color(&self.tabs.tabs[i], Shared::get(cx).settings());
        let path = self.tabs.tabs[i].path().to_path_buf();
        let icon = match self.tabs.tabs[i].glyph().is_some() {
            true => None,
            false => super::sidebar::cached_path_icon(&path, folder, m::ICON_SMALL, window, cx).1,
        };
        let tab = &self.tabs.tabs[i];
        let id = tab.id;
        let active = i == self.tabs.active;
        let dragging = self.tabs.bar.drag.is_some();
        let hovered = !dragging && self.tabs.bar.hovered == Some(id);
        let h = height - m::TAB_TOP_GAP;
        let show_close =
            !tab.pinned && !dragging && (active || hovered) && (active || item.w >= m::TAB_CLOSE_MIN_WIDTH);
        let title = tab.title(cx);
        let title = match tab.shows_full_path(cx) && !tab.pinned {
            true => {
                let close = if show_close { m::TAB_CLOSE_SIZE } else { 0.0 };
                let room = item.w - 2.0 * m::TAB_PAD - m::ICON_SMALL - m::ICON_GAP - close;
                crate::tabs::title::fit_path(window, self.font.as_ref(), &title, room).map_or(title, Into::into)
            }
            false => title,
        };
        let look = paint::TabLook {
            active,
            hovered,
            drop_target: self.tabs.bar.onto == Some(id),
            group: self.tabs.group_of(i).map(|g| crate::tabs::menu::rgb(g.color)),
            separator: !active && !hovered && next_plain,
            loading: tab.is_loading(cx),
            icon,
            shell: tab.terms.shell_tab,
            glyph: tab.glyph(),
            title: title.into_owned().into(),
        };
        let settings = &Shared::get(cx).settings();
        let body = paint::tab(tab, &look, item.w, h, p, settings);
        let close = show_close.then(|| {
            paint::close_button(p)
                .id(("tab_close", id))
                .absolute()
                .right(px(0.0))
                .top(px((h - m::TAB_CLOSE_SIZE) / 2.0))
                .hover(|s| s.bg(crate::theme::mix(p.layer, p.text, 0.14)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |root, _, window, cx| root.close_tab_by_pointer(id, window, cx)))
        });
        let grab_x = item.x;
        let width = if tab.pinned { m::TAB_PINNED_WIDTH } else { self.tabs.bar.tab_width };
        let mut el = body
            .id(("tab", id))
            .on_hover(cx.listener(move |root, over: &bool, _, cx| {
                let now = if *over { Some(id) } else { root.tabs.bar.hovered.filter(|h| *h != id) };
                if root.tabs.bar.hovered != now {
                    root.tabs.bar.hovered = now;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if root.tabs.position_of(id).is_none() {
                        return;
                    }
                    let origin = point(f32::from(e.position.x), f32::from(e.position.y));
                    let grab = point(origin.x - grab_x, origin.y - m::TAB_TOP_GAP);
                    let shown_before = Some(root.tabs.active_tab().id);
                    let ids = vec![id];
                    root.tabs.bar.pending = Some(Pending { ids, group: None, origin, grab, width, shown_before });
                    root.tab_cmd(TabCmd::Activate(id), window, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |root, _, window, cx| root.close_tab_by_pointer(id, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let Some(i) = root.tabs.position_of(id) else { return };
                    let others = Windows::others_with_peers(&root.id, cx);
                    let send = root.tab_sender(cx);
                    let entries = crate::tabs::menu::tab_menu(&root.tabs, i, &others, &send, cx);
                    root.open_menu(entries, e.position, window, cx);
                }),
            )
            .children(close);
        el = super::tab_drag_out::system_drag(el, cx);
        // The tooltip is the tab's full path; none over a drag or an open menu.
        if !dragging && self.menu.is_none() && !cx.has_active_drag() {
            // Built when shown, not on every render of every tab.
            let root = cx.weak_entity();
            el = el.tooltip(move |window, cx| {
                let path = root.upgrade().and_then(|root| {
                    let tab = root.read(cx).tabs.tabs.iter().find(|t| t.id == id)?;
                    Some(tab.path().to_string_lossy().into_owned())
                });
                Tooltip::text(path.unwrap_or_default())(window, cx)
            });
        }
        // Files dropped on a tab go into its folder; hovering it a moment during a file drag shows it.
        let el = el
            .on_drag_move::<crate::drop::FileDrag>(cx.listener(
                move |root, e: &DragMoveEvent<crate::drop::FileDrag>, window, cx| {
                    root.spring_over(id, e.bounds.contains(&e.event.position), window, cx);
                },
            ))
            .on_drag_move::<gpui::ExternalPaths>(cx.listener(
                move |root, e: &DragMoveEvent<gpui::ExternalPaths>, window, cx| {
                    root.spring_over(id, e.bounds.contains(&e.event.position), window, cx);
                },
            ));
        let folder = tab.drop_folder();
        crate::drop::target(el, folder, crate::theme::mix(p.window, p.accent, 0.25)).into_any_element()
    }

    fn chip_element(&self, item: &Item, g: usize, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let group = &self.tabs.groups[g];
        let gid = group.id.clone();
        let count = self.tabs.group_span(&gid).len();
        let dragging = self.tabs.bar.drag.is_some();
        let key = item.key;
        let hovered = !dragging && self.tabs.bar.hovered == Some(key);
        let name = group_label(&group.name);
        let tip = filemar_i18n::tn!("tabs.group_tab_count", count, name, count);
        let width =
            item.w + if group.collapsed { 0.0 } else { bar::tabs_width(&self.tabs, &self.tabs.group_tab_ids(&gid)) };
        let grab_x = item.x;
        let (toggle_id, menu_id, drag_id) = (gid.clone(), gid.clone(), gid);
        let chip = paint::chip(group, count, hovered, item.w, height - m::TAB_TOP_GAP)
            .id(("chip", key))
            // No tooltip over a drag or the chip's open menu.
            .when(!dragging && self.menu.is_none(), |d| d.tooltip(Tooltip::text(tip)))
            .on_hover(cx.listener(move |root, over: &bool, _, cx| {
                let now = if *over { Some(key) } else { root.tabs.bar.hovered.filter(|h| *h != key) };
                if root.tabs.bar.hovered != now {
                    root.tabs.bar.hovered = now;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    // A fresh press: only a drag that starts from it suppresses its click.
                    root.tabs.bar.suppress_click = false;
                    let origin = point(f32::from(e.position.x), f32::from(e.position.y));
                    let grab = point(origin.x - grab_x, origin.y - m::TAB_TOP_GAP);
                    let ids = root.tabs.group_tab_ids(&drag_id);
                    let group = Some(drag_id.clone());
                    root.tabs.bar.pending = Some(Pending { ids, group, origin, grab, width, shown_before: None });
                }),
            )
            .on_click(cx.listener(move |root, _, window, cx| {
                if !std::mem::take(&mut root.tabs.bar.suppress_click) {
                    root.tab_cmd(TabCmd::ToggleGroup(toggle_id.clone()), window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |root, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let others = Windows::others_with_peers(&root.id, cx);
                    let send = root.tab_sender(cx);
                    let entries = crate::tabs::menu::group_menu(&root.tabs, &menu_id, &others, &send, cx);
                    root.open_menu(entries, e.position, window, cx);
                }),
            );
        super::tab_drag_out::system_drag(chip, cx).into_any_element()
    }

    /// A file drag moved; `inside`: over tab `id`. Hovering a tab [`SPRING_DELAY`] shows it ("spring-loaded").
    fn spring_over(&mut self, id: u64, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        let bar = &mut self.tabs.bar;
        if !inside {
            if bar.spring.is_some_and(|(t, _)| t == id) {
                bar.spring = None;
            }
            return;
        }
        if bar.spring.is_some_and(|(t, _)| t == id) {
            return;
        }
        let since = anim::now();
        bar.spring = Some((id, since));
        cx.spawn_in(window, async move |root, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs_f64(SPRING_DELAY)).await;
            let _ = root.update_in(cx, |root, window, cx| {
                // Still over the same tab, and the drag still runs.
                if root.tabs.bar.spring != Some((id, since)) || !cx.has_active_drag() {
                    return;
                }
                root.tabs.bar.spring = None;
                if let Some(i) = root.tabs.position_of(id).filter(|&i| i != root.tabs.active) {
                    root.activate_tab(i, window, cx);
                }
            });
        })
        .detach();
    }

    /// Closes tab `id` with the pointer (close button, middle click): the tabs keep their width while the pointer
    /// stays over the bar, so the next close button lands under it.
    fn close_tab_by_pointer(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.position_of(id).is_none() {
            return;
        }
        self.tabs.bar.freeze_width();
        self.tab_cmd(TabCmd::Close(id), window, cx);
    }

    /// The colored line over each group's chip and members: (x0, x1, color) in window points.
    fn group_lines(&self, items: &[Item]) -> Vec<(f32, f32, gpui::Rgba)> {
        let mut lines = Vec::new();
        let mut i = 0;
        while i < items.len() {
            let Kind::Chip(g) = items[i].kind else {
                i += 1;
                continue;
            };
            let gid = self.tabs.groups[g].id.as_str();
            let x0 = items[i].x;
            let mut x1 = items[i].x + items[i].w - m::GROUP_CHIP_MARGIN;
            i += 1;
            while i < items.len()
                && matches!(items[i].kind, Kind::Tab(t) | Kind::Pair(t) if self.tabs.tabs[t].group.as_deref() == Some(gid))
            {
                x1 = x1.max(items[i].x + items[i].w);
                i += 1;
            }
            lines.push((x0, x1, crate::tabs::menu::rgb(self.tabs.groups[g].color)));
        }
        lines
    }

    /// Where dragged tabs would land in the bar (window x of the gap), for the insertion marker.
    fn insertion_marker(&self) -> Option<f32> {
        let bar = &self.tabs.bar;
        let drag = bar.drag.as_ref().filter(|d| !d.detached && bar.onto.is_none())?;
        let k = crate::tabs::drag::insertion(&bar.units, drag.probe(bar.strip));
        let end = bar.units.last().map_or(bar.strip.left, |u| u.x1);
        Some(bar.units.get(k).map_or(end, |u| u.x0))
    }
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
