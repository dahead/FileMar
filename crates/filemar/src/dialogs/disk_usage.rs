//! Tools → Disk usage: scans the shown folder on a worker and draws it as a squarified treemap, three levels deep
//! (`treemap`). Clicking a folder zooms into it, the path above goes back up; "Show in list" opens the zoomed
//! folder. Esc closes it.

use super::base::pump;
use super::treemap::{self, MapLayout};
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{self, link};
use crate::widgets::{button, modal, primary_button};
use filemar_core::keys::Key;
use filemar_fs::control::Control;
use filemar_fs::path::LocalPath;
use filemar_fs::usage::{self, NodeKind, ScanProgress, UsageId, UsageTree};
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::format;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    App, Context, Div, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Pixels, Point, Render, StatefulInteractiveElement as _, Styled as _, Task, Window,
    canvas, div, prelude::FluentBuilder as _, px,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

enum Msg {
    Progress(ScanProgress),
    Done(Box<UsageTree>),
}

pub(crate) enum UsageAction {
    Close,
    /// Show this folder in the list.
    Go(PathBuf),
}

pub(crate) struct DiskUsage {
    root: LocalPath,
    progress: ScanProgress,
    tree: Option<Rc<UsageTree>>,
    /// Node shown (zoomed into).
    current: UsageId,
    control: Control,
    _pump: Task<()>,
    focus: FocusHandle,
    pointer: Option<Point<Pixels>>,
    layout: Rc<RefCell<MapLayout>>,
}

impl EventEmitter<UsageAction> for DiskUsage {}

impl Focusable for DiskUsage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for DiskUsage {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl DiskUsage {
    pub(crate) fn new(root: LocalPath, cx: &mut Context<Self>) -> Self {
        let platform = filemar_platform::current();
        let (tx, task) = pump(cx, |this: &mut Self, msg, cx| {
            match msg {
                Msg::Progress(progress) => this.progress = progress,
                Msg::Done(tree) => this.tree = Some(Rc::new(*tree)),
            }
            cx.notify();
        });
        let control = Control::new();
        let (worker_control, worker_root) = (control.clone(), root.clone());
        filemar_ui_base::worker::spawn("disk-usage", move || {
            let reader = platform.dir_reader();
            let result = usage::scan_usage(&worker_root, reader.as_ref(), &worker_control, &mut |p| {
                let _ = tx.unbounded_send(Msg::Progress(p));
            });
            if let Ok(tree) = result {
                let _ = tx.unbounded_send(Msg::Done(Box::new(tree)));
            }
        });
        DiskUsage {
            root,
            progress: ScanProgress::default(),
            tree: None,
            current: UsageId::ROOT,
            control,
            _pump: task,
            focus: cx.focus_handle(),
            pointer: None,
            layout: Rc::default(),
        }
    }

    fn scanning(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut size = String::new();
        format::size_human(self.progress.bytes, &mut size);
        let mut files = String::new();
        format::thousands(self.progress.files, &mut files);
        let unreadable = unreadable_folders(self.progress.unreadable, p);
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(div().text_color(p.text_secondary).child(self.root.to_string_lossy().into_owned()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(controls::busy_indicator(120.0, p))
                    .child(tf!("disk.scanning_files", size, files))
                    .child(button("cancel-scan", t("common.cancel"), p).on_click(cx.listener(|this, _, _, cx| {
                        this.control.cancel();
                        cx.emit(UsageAction::Close);
                    }))),
            )
            .children(unreadable)
    }

    /// The zoomed folder's path (each part goes back up) and its totals.
    fn header(&self, tree: &UsageTree, p: &Palette, cx: &mut Context<Self>) -> Div {
        let mut chain: Vec<UsageId> = tree.ancestry(self.current).collect();
        chain.reverse();
        let mut path = div().flex().flex_wrap().items_center().gap(px(6.0));
        for (k, &node) in chain.iter().enumerate() {
            let name = match tree[node].kind.name() {
                Some(name) => name.as_str().to_owned(),
                None => tree.root.to_string_lossy().into_owned(),
            };
            if k + 1 == chain.len() {
                path = path.child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(name));
            } else {
                path = path
                    .child(link(("crumb", node.index()), name, p).on_click(cx.listener(move |this, _, _, cx| {
                        this.current = node;
                        cx.notify();
                    })))
                    .child(div().text_color(p.text_tertiary).child("›"));
            }
        }
        let n = &tree[self.current];
        let mut size = String::new();
        format::size_human(n.size, &mut size);
        let mut files = String::new();
        format::thousands(n.files, &mut files);
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .mb(px(6.0))
            .child(path)
            .child(div().text_color(p.text_secondary).child(tf!("disk.size_in_files", size, files)))
            .children(unreadable_folders(tree.unreadable, p))
    }

    fn map(
        &mut self,
        tree: Rc<UsageTree>,
        height: f32,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hit = treemap::hit(&self.layout.borrow(), &tree, self.pointer);
        let tooltip = hit.zip(self.pointer).map(|(hit, at)| {
            let node = hit.node;
            let n = &tree[node];
            let mut size = String::new();
            format::size_human(n.size, &mut size);
            let name = match n.kind {
                NodeKind::SmallerFiles => tf!("disk.smaller_files", n.files),
                NodeKind::Root | NodeKind::Folder(_) | NodeKind::File(_) => {
                    tree.path(node).to_string_lossy().into_owned()
                }
            };
            let origin = self.layout.borrow().bounds.origin;
            (MapTip { name, size }, at - origin)
        });
        let (layout, current, pointer, paint_tree) = (self.layout.clone(), self.current, self.pointer, tree.clone());
        div()
            .id("treemap")
            .relative()
            .w_full()
            .h(px(height))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .bg(p.layer)
            .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, cx| {
                this.pointer = Some(e.position);
                cx.notify();
            }))
            .on_hover(cx.listener(|this, over: &bool, window, cx| {
                // Hover flickers while the map re-renders: only a pointer really outside clears it.
                if !over && !this.layout.borrow().bounds.contains(&window.mouse_position()) {
                    this.pointer = None;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                    let Some(tree) = this.tree.clone() else { return };
                    if let Some(folder) =
                        treemap::hit(&this.layout.borrow(), &tree, Some(e.position)).and_then(|h| h.folder)
                    {
                        this.current = folder;
                        cx.notify();
                    }
                }),
            )
            .child(
                canvas(
                    move |bounds, window, _| {
                        let mut l = layout.borrow_mut();
                        l.bounds = bounds;
                        treemap::layout(&tree, current, &mut l, p);
                        // The text style of the window (UI font) is known while laying out, not while painting.
                        (layout.clone(), window.text_style().font())
                    },
                    move |_, (layout, font), window, cx| {
                        treemap::paint(&layout.borrow(), &paint_tree, pointer, font, p, window, cx)
                    },
                )
                .size_full(),
            )
            .when_some(tooltip, |d, (tip, at)| d.child(tooltip_box(tip, at, p)))
    }
}

/// The line that says how many folders could not be read (their contents count as empty), if any.
fn unreadable_folders(count: u64, p: &Palette) -> Option<Div> {
    (count > 0).then(|| {
        let mut number = String::new();
        format::thousands(count, &mut number);
        div().text_color(p.text_secondary).child(filemar_i18n::tn!("props.unreadable_folders", count, number))
    })
}

/// What the map says about the item under the pointer.
struct MapTip {
    /// Its path, or what the cell stands for.
    name: String,
    /// Its size, as shown.
    size: String,
}

/// The hover text of the map, next to the pointer.
fn tooltip_box(tip: MapTip, at: Point<Pixels>, p: &Palette) -> Div {
    div()
        .absolute()
        .left(at.x + px(14.0))
        .top(at.y + px(18.0))
        .max_w(px(420.0))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .border_1()
        .dress(&p.surface(Part::Popup, State::Rest))
        .text_size(px(m::FONT_SMALL))
        .child(div().child(tip.name))
        .child(div().text_color(p.text_secondary).child(tip.size))
}

impl Render for DiskUsage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let screen = window.viewport_size();
        let width = (f32::from(screen.width) - 80.0).min(1100.0);
        let height = (f32::from(screen.height) - 120.0).min(760.0);
        let mut frame = modal::dialog_frame(width, p)
            .id("disk-usage")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
                    cx.stop_propagation();
                    cx.emit(UsageAction::Close);
                }
            }))
            .child(controls::heading(t("disk.disk_usage"), m::FONT_HEADING).mb(px(4.0)));
        let mut buttons = Vec::new();
        match self.tree.clone() {
            None => frame = frame.child(self.scanning(p, cx).h(px(height - 60.0))),
            Some(tree) => {
                frame = frame.child(self.header(&tree, p, cx)).child(self.map(tree.clone(), height - 120.0, p, cx));
                let path = tree.path(self.current);
                buttons.push(
                    primary_button("show", t("disk.show_list"), p)
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(UsageAction::Go(path.clone()))))
                        .into_any_element(),
                );
            }
        }
        buttons.push(
            button("close", t("common.close"), p)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(UsageAction::Close)))
                .into_any_element(),
        );
        frame.child(modal::button_row(buttons))
    }
}
