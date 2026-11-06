//! Tools → Disk usage: scans the shown folder on a worker and draws it as a squarified treemap, three levels deep.
//! Clicking a folder zooms into it, the path above goes back up; "Show in list" opens the zoomed folder.

use crate::list::format;
use crate::theme::{Palette, metrics as m, mix};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use filemar_core::control::Control;
use filemar_core::disk_usage::{self, NodeKind, ScanProgress, UsageTree};
use filemar_core::folder_colors::PALETTE;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_platform::Platform;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

/// Levels drawn below the zoomed folder.
const DEPTH: u32 = 3;
/// Height of a folder's name strip inside the map.
const LABEL: f32 = 16.0;

enum Msg {
    Progress(ScanProgress),
    Done(Box<UsageTree>),
}

pub enum UsageAction {
    Close,
    /// Show this folder in the list.
    Go(PathBuf),
}

pub struct DiskUsage {
    root: PathBuf,
    progress: ScanProgress,
    tree: Option<Box<UsageTree>>,
    /// Node shown (zoomed into).
    current: u32,
    control: Control,
    rx: Receiver<Msg>,
    /// Layout scratch per depth: sizes and rectangles.
    scratch: Vec<(Vec<u64>, Vec<disk_usage::Rect>)>,
}

impl Drop for DiskUsage {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl DiskUsage {
    pub fn open(platform: &'static dyn Platform, root: PathBuf, ctx: &egui::Context) -> Self {
        let (tx, rx) = channel();
        let control = Control::new();
        let (worker_control, worker_root, ctx) = (control.clone(), root.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("disk-usage".into()).spawn(move || {
            let reader = platform.dir_reader();
            let result = disk_usage::scan(&worker_root, reader.as_ref(), &worker_control, &mut |p| {
                let _ = tx.send(Msg::Progress(p));
                ctx.request_repaint();
            });
            if let Ok(tree) = result {
                let _ = tx.send(Msg::Done(Box::new(tree)));
                ctx.request_repaint();
            }
        });
        Self { root, progress: ScanProgress::default(), tree: None, current: 0, control, rx, scratch: Vec::new() }
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> Option<UsageAction> {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Progress(progress) => self.progress = progress,
                Msg::Done(tree) => self.tree = Some(tree),
            }
        }
        let screen = ui.ctx().content_rect();
        let size = vec2((screen.width() - 80.0).min(1100.0), (screen.height() - 120.0).min(760.0));
        ui.set_width(size.x);
        let mut action = None;
        ui.label(egui::RichText::new(t("Disk usage")).size(m::FONT_HEADING).strong());
        ui.add_space(4.0);
        match self.tree.take() {
            None => {
                self.scanning_ui(ui, p, &mut action);
                ui.add_space(size.y - 60.0);
            }
            Some(tree) => {
                self.header_ui(ui, &tree, p, &mut action);
                let (rect, _) = ui.allocate_exact_size(vec2(size.x, size.y - 90.0), Sense::hover());
                self.map_ui(ui, rect, &tree, p);
                self.tree = Some(tree);
            }
        }
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(t("Close")).clicked() {
                action = Some(UsageAction::Close);
            }
            if let Some(tree) = &self.tree
                && ui.button(t("Show in list")).clicked()
            {
                action = Some(UsageAction::Go(tree.path(self.current)));
            }
        });
        action
    }

    fn scanning_ui(&mut self, ui: &mut Ui, p: &Palette, action: &mut Option<UsageAction>) {
        ui.label(egui::RichText::new(self.root.to_string_lossy()).color(p.text_secondary));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spinner();
            let mut size = String::new();
            format::size_human(self.progress.bytes, &mut size);
            let mut files = String::new();
            format::thousands(self.progress.files, &mut files);
            ui.label(tf!("Scanning … {} in {} files", size, files));
            if ui.button(t("Cancel")).clicked() {
                self.control.cancel();
                *action = Some(UsageAction::Close);
            }
        });
    }

    /// The zoomed folder's path (each part goes back up) and its totals.
    fn header_ui(&mut self, ui: &mut Ui, tree: &UsageTree, p: &Palette, _action: &mut Option<UsageAction>) {
        let mut chain = vec![self.current];
        while let Some(&last) = chain.last().filter(|&&i| i != 0) {
            chain.push(tree.nodes[last as usize].parent);
        }
        chain.reverse();
        ui.horizontal_wrapped(|ui| {
            for (k, &node) in chain.iter().enumerate() {
                let name = if node == 0 {
                    tree.root.to_string_lossy().into_owned()
                } else {
                    tree.nodes[node as usize].name.clone()
                };
                if k + 1 == chain.len() {
                    ui.label(egui::RichText::new(name).strong());
                } else {
                    if ui.link(name).clicked() {
                        self.current = node;
                    }
                    ui.label(egui::RichText::new("›").color(p.text_tertiary));
                }
            }
        });
        let node = &tree.nodes[self.current as usize];
        let mut size = String::new();
        format::size_human(node.size, &mut size);
        let mut files = String::new();
        format::thousands(node.files, &mut files);
        ui.label(egui::RichText::new(tf!("{} in {} files", size, files)).color(p.text_secondary));
        ui.add_space(6.0);
    }

    fn map_ui(&mut self, ui: &mut Ui, rect: Rect, tree: &UsageTree, p: &Palette) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, m::RADIUS_CONTROL, p.layer);
        let resp = ui.interact(rect, ui.scope_id().with("treemap"), Sense::click());
        let pointer = resp.hover_pos();
        let mut hit = None;
        let font = egui::TextStyle::Small.resolve(ui.style());
        let mut draw = Draw { tree, painter: &painter, p, font, pointer, hit: &mut hit, scratch: &mut self.scratch };
        draw.node(self.current, rect.shrink(2.0), 0, None);
        if let Some((node, _)) = hit {
            let n = &tree.nodes[node as usize];
            let mut size = String::new();
            format::size_human(n.size, &mut size);
            let name = match n.kind {
                NodeKind::SmallerFiles => tf!("{} smaller files", n.files),
                _ => tree.path(node).to_string_lossy().into_owned(),
            };
            resp.clone().on_hover_text_at_pointer(format!("{name}\n{size}"));
        }
        if resp.clicked()
            && let Some((_, folder)) = hit
            && let Some(folder) = folder
        {
            self.current = folder;
        }
    }
}

struct Draw<'a> {
    tree: &'a UsageTree,
    painter: &'a egui::Painter,
    p: &'a Palette,
    font: FontId,
    pointer: Option<Pos2>,
    /// Deepest node under the pointer, and the folder a click there zooms into.
    hit: &'a mut Option<(u32, Option<u32>)>,
    /// Layout scratch per depth (no allocation per frame once grown).
    scratch: &'a mut Vec<(Vec<u64>, Vec<disk_usage::Rect>)>,
}

impl Draw<'_> {
    fn node(&mut self, index: u32, area: Rect, depth: u32, base: Option<Color32>) {
        let children = &self.tree.nodes[index as usize].children;
        if children.is_empty() || area.width() < 2.0 || area.height() < 2.0 {
            return;
        }
        if self.scratch.len() <= depth as usize {
            self.scratch.resize_with(depth as usize + 1, Default::default);
        }
        let (mut sizes, mut rects) = std::mem::take(&mut self.scratch[depth as usize]);
        sizes.clear();
        sizes.extend(children.iter().map(|&c| self.tree.nodes[c as usize].size));
        disk_usage::squarify(&sizes, [area.left(), area.top(), area.width(), area.height()], &mut rects);
        for (k, (&child, r)) in children.iter().zip(rects.iter()).enumerate() {
            let rect = Rect::from_min_size(pos2(r[0], r[1]), vec2(r[2], r[3]));
            if rect.width() < 1.0 || rect.height() < 1.0 {
                continue;
            }
            let base = base.unwrap_or_else(|| {
                let (_, c) = PALETTE[k % PALETTE.len()];
                Color32::from_rgb(c.0, c.1, c.2)
            });
            self.cell(child, rect, depth, base);
        }
        self.scratch[depth as usize] = (sizes, rects);
    }

    fn cell(&mut self, index: u32, rect: Rect, depth: u32, base: Color32) {
        let node = &self.tree.nodes[index as usize];
        let fill = match node.kind {
            NodeKind::SmallerFiles => mix(self.p.layer, self.p.text, 0.18),
            NodeKind::File => mix(base, self.p.content, 0.35),
            NodeKind::Folder => mix(base, self.p.content, 0.55 - 0.12 * depth as f32),
        };
        let hovered = self.pointer.is_some_and(|pt| rect.contains(pt));
        let fill = if hovered && node.kind != NodeKind::Folder { mix(fill, Color32::WHITE, 0.15) } else { fill };
        self.painter.rect_filled(rect, 2.0, fill);
        self.painter.rect_stroke(rect, 2.0, Stroke::new(1.0, self.p.layer), StrokeKind::Inside);
        if hovered {
            let zoom = (node.kind == NodeKind::Folder).then_some(index);
            let keep_zoom = self.hit.and_then(|(_, z)| z);
            *self.hit = Some((index, zoom.or(keep_zoom)));
        }
        let name = match node.kind {
            NodeKind::SmallerFiles => tf!("{} smaller files", node.files),
            _ => node.name.clone(),
        };
        let label_fits = rect.width() > 48.0 && rect.height() > LABEL + 2.0;
        if node.kind == NodeKind::Folder && depth + 1 < DEPTH && rect.width() > 40.0 && rect.height() > LABEL + 24.0 {
            self.label(
                rect.left_top() + vec2(4.0, LABEL / 2.0 + 1.0),
                Align2::LEFT_CENTER,
                &name,
                node.size,
                rect.width() - 8.0,
            );
            let inner = Rect::from_min_max(rect.min + vec2(2.0, LABEL + 1.0), rect.max - vec2(2.0, 2.0));
            self.node(index, inner, depth + 1, Some(base));
        } else if label_fits {
            self.label(rect.center(), Align2::CENTER_CENTER, &name, node.size, rect.width() - 8.0);
        }
    }

    fn label(&self, at: Pos2, align: Align2, name: &str, size: u64, max_width: f32) {
        let mut text = String::with_capacity(name.len() + 12);
        format::size_human(size, &mut text);
        // `size_human` writes into an empty buffer: the name goes in front afterwards.
        text.insert_str(0, "  ");
        text.insert_str(0, name);
        let mut job = egui::text::LayoutJob::simple_singleline(text, self.font.clone(), self.p.text);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(8.0));
        let galley = self.painter.layout_job(job);
        let pos = align.anchor_size(at, galley.size()).min;
        self.painter.galley(pos, galley, self.p.text);
    }
}
