//! The navigation pane on the left: pinned folders, favorites and the platform's locations (user folders, cloud
//! folders, bookmarks, drives, network), grouped under headers that collapse with a click. The shown folder is
//! highlighted; click opens, middle click opens in a new tab, the context menu has the rest.

use crate::icons::Icons;
use crate::theme::{self, Palette, metrics as m};
use egui::{Align2, Color32, Rect, Sense, TextStyle, Ui, pos2, vec2};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_platform::dnd::DropEffect;
use filemar_platform::{Location, LocationGroup, LocationKind};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub enum SideAction {
    Go(PathBuf),
    GoNewTab(PathBuf),
    NewWindow(PathBuf),
    Pin(PathBuf),
    Unpin(PathBuf),
    RemoveFavorite(PathBuf),
    /// Connect a remembered network drive (path, share).
    Reconnect(PathBuf, String),
    /// Disconnect a network drive or unmount a network mount.
    Disconnect(PathBuf),
}

pub struct SideEnv<'a> {
    pub settings: &'a Settings,
    pub locations: Option<&'a [Location]>,
    pub folder: &'a Path,
    pub palette: &'static Palette,
    pub icons: &'a mut Icons,
    /// Network locations and their states (re-read in the background).
    pub network: std::sync::Arc<crate::network::NetSnapshot>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Section {
    Pinned,
    Favorites,
    Group(LocationGroup),
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Pinned => t("Pinned"),
            Section::Favorites => t("Favorites"),
            Section::Group(LocationGroup::User) => t("Folders"),
            Section::Group(LocationGroup::Cloud) => t("Cloud"),
            Section::Group(LocationGroup::Bookmarks) => t("Bookmarks"),
            Section::Group(LocationGroup::Drives) => t("Drives"),
            Section::Group(LocationGroup::Network) => t("Network"),
        }
    }
}

struct Row<'a> {
    name: std::borrow::Cow<'a, str>,
    path: &'a Path,
    indent: u8,
    /// Grayed out (disconnected network drive).
    dim: bool,
    /// A network location that did not answer (red mark).
    unreachable: bool,
    /// Network locations: whether connected, and the share (`\\\\server\\share`).
    network: Option<(bool, Option<&'a str>)>,
}

#[derive(Default)]
pub struct Sidebar {
    collapsed: HashSet<Section>,
    /// Keyboard focus (F6): index of the highlighted row among the visible rows.
    focus: Option<usize>,
    /// Rows counted while drawing (the next frame's limit for the keyboard).
    counter: usize,
    rows_shown: usize,
    /// Enter was pressed on the highlighted row; the highlight moved (scroll it into view).
    enter: bool,
    moved: bool,
}

impl Sidebar {
    pub fn has_focus(&self) -> bool {
        self.focus.is_some()
    }

    /// Gives the keyboard to the pane, starting at its first row.
    pub fn take_focus(&mut self) {
        self.focus = Some(0);
        self.moved = true;
    }

    pub fn blur(&mut self) {
        self.focus = None;
    }

    /// Takes the pane's keys out of the input before the commands see them (Enter would open the list's item).
    /// Esc gives the keyboard back to the list.
    pub fn take_keys(&mut self, ctx: &egui::Context) {
        let Some(focus) = self.focus else { return };
        // A text field or a shell took the keyboard (Ctrl+L, Ctrl+F, a click): the pane lets go.
        if ctx.memory(|m| m.focused().is_some()) {
            self.focus = None;
            return;
        }
        let last = self.rows_shown.saturating_sub(1);
        let mut next = focus as isize;
        ctx.input_mut(|i| {
            let mut take = |k: egui::Key| i.consume_key(egui::Modifiers::NONE, k);
            if take(egui::Key::ArrowDown) {
                next += 1;
            }
            if take(egui::Key::ArrowUp) {
                next -= 1;
            }
            if take(egui::Key::PageDown) {
                next += 10;
            }
            if take(egui::Key::PageUp) {
                next -= 10;
            }
            if take(egui::Key::Home) {
                next = 0;
            }
            if take(egui::Key::End) {
                next = last as isize;
            }
            self.enter |= take(egui::Key::Enter) || take(egui::Key::Space);
            if take(egui::Key::Escape) {
                self.focus = None;
            }
        });
        if self.focus.is_some() {
            let next = (next.max(0) as usize).min(last);
            self.moved |= next != focus;
            self.focus = Some(next);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, env: &mut SideEnv) -> Option<SideAction> {
        let mut action = None;
        self.counter = 0;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(6.0);
            let s = env.settings;
            let pinned = s.pinned_folders.iter().map(|p| row_for(Path::new(p)));
            self.section(ui, env, Section::Pinned, pinned.collect(), &mut action);
            let favorites = s.favorites.iter().map(|p| row_for(Path::new(p)));
            self.section(ui, env, Section::Favorites, favorites.collect(), &mut action);
            let Some(locations) = env.locations else {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.spinner();
                });
                return;
            };
            let net = env.network.clone();
            for group in [
                LocationGroup::User,
                LocationGroup::Cloud,
                LocationGroup::Bookmarks,
                LocationGroup::Drives,
                LocationGroup::Network,
            ] {
                // Network locations come from the monitor once it has checked them (drives mapped later included).
                let source = if group == LocationGroup::Network && net.ready { &net.locations[..] } else { locations };
                // "This PC" leads the drives: all drives and mounted volumes as one folder.
                let this_pc = (group == LocationGroup::Drives).then(|| Row {
                    name: t("This PC").into(),
                    path: Path::new(filemar_core::virtual_folder::THIS_PC),
                    indent: 0,
                    dim: false,
                    unreachable: false,
                    network: None,
                });
                let rows: Vec<Row> = this_pc
                    .into_iter()
                    .chain(source.iter().filter(|l| l.group == group).map(|l| {
                        let state = net.states.get(&l.path);
                        let remembered = l.kind == LocationKind::NetworkDrive { connected: false };
                        let connected = state.map_or(!remembered, |s| s.connected);
                        let unreachable = state.is_some_and(|s| !s.reachable);
                        Row {
                            name: l.name.as_str().into(),
                            path: &l.path,
                            indent: l.indent,
                            dim: !connected || unreachable,
                            unreachable,
                            network: (group == LocationGroup::Network).then_some((connected, l.remote.as_deref())),
                        }
                    }))
                    .collect();
                self.section(ui, env, Section::Group(group), rows, &mut action);
            }
        });
        self.rows_shown = self.counter;
        self.enter = false;
        self.moved = false;
        action
    }

    fn section(
        &mut self,
        ui: &mut Ui,
        env: &mut SideEnv,
        section: Section,
        rows: Vec<Row>,
        action: &mut Option<SideAction>,
    ) {
        if rows.is_empty() {
            return;
        }
        let p = env.palette;
        let collapsed = self.collapsed.contains(&section);
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(width, m::SIDEBAR_ROW_HEIGHT - 4.0), Sense::click());
        let small = TextStyle::Small.resolve(ui.style());
        let color = if resp.hovered() { p.text } else { p.text_secondary };
        let arrow = if collapsed { "›" } else { "⌄" };
        ui.painter().text(rect.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, arrow, small.clone(), color);
        ui.painter().text(rect.left_center() + vec2(26.0, 0.0), Align2::LEFT_CENTER, section.title(), small, color);
        if resp.clicked() {
            if collapsed {
                self.collapsed.remove(&section);
            } else {
                self.collapsed.insert(section);
            }
        }
        if !collapsed {
            for row in &rows {
                let focused = self.focus == Some(self.counter);
                self.counter += 1;
                let resp = row_ui(ui, env, section, row, focused);
                if focused {
                    if self.moved {
                        ui.scroll_to_rect(resp.1, None);
                    }
                    if self.enter {
                        *action = Some(SideAction::Go(row.path.to_path_buf()));
                    }
                }
                if let Some(a) = resp.0 {
                    *action = Some(a);
                }
            }
        }
        ui.add_space(6.0);
    }
}

fn row_for(path: &Path) -> Row<'_> {
    Row { name: crate::tabs::folder_title(path), path, indent: 0, dim: false, unreachable: false, network: None }
}

/// One entry; returns its action and its rectangle.
fn row_ui(ui: &mut Ui, env: &mut SideEnv, section: Section, row: &Row, focused: bool) -> (Option<SideAction>, Rect) {
    let p = env.palette;
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, m::SIDEBAR_ROW_HEIGHT), Sense::click());
    let case = env.settings.folder_colors.case();
    let current = case.eq(&row.path.to_string_lossy(), &env.folder.to_string_lossy());
    // A file drag over the entry drops into that folder.
    let drop_here = crate::drop::offer(ui.ctx(), rect, row.path).is_some_and(|e| e != DropEffect::None);
    let fill = match (current || drop_here, resp.is_pointer_button_down_on(), resp.hovered()) {
        (true, _, _) => theme::mix(p.content, p.accent, if drop_here { 0.28 } else { 0.18 }),
        (false, true, _) => theme::mix(p.content, p.text, 0.05),
        (false, false, true) => theme::mix(p.content, p.text, 0.08),
        _ => Color32::TRANSPARENT,
    };
    let inner = rect.shrink2(vec2(4.0, 1.0));
    ui.painter().rect_filled(inner, m::RADIUS_CONTROL, fill);
    if focused {
        ui.painter().rect_stroke(inner, m::RADIUS_CONTROL, egui::Stroke::new(1.5, p.accent), egui::StrokeKind::Inside);
    }
    let x = inner.left() + 12.0 + row.indent as f32 * m::SIDEBAR_INDENT;
    let px = (m::ICON_SMALL * ui.ctx().pixels_per_point()).round() as u32;
    let icon = match env.settings.folder_colors.get(row.path) {
        Some(color) => env.icons.folder_icon(color, px),
        None => env.icons.type_icon("", true, px),
    };
    let icon_rect = Rect::from_center_size(pos2(x + 8.0, inner.center().y), vec2(16.0, 16.0));
    if let Some(icon) = icon {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let tint = if row.dim { Color32::from_white_alpha(110) } else { Color32::WHITE };
        ui.painter().image(icon.id, icon_rect, uv, tint);
    }
    if row.unreachable {
        // A small red cross at the icon's corner, like Explorer's disconnected drives.
        let c = icon_rect.right_bottom() - vec2(2.0, 2.0);
        ui.painter().circle_filled(c, 4.5, Color32::from_rgb(0xC4, 0x2B, 0x1C));
        let stroke = egui::Stroke::new(1.2, Color32::WHITE);
        ui.painter().line_segment([c + vec2(-2.0, -2.0), c + vec2(2.0, 2.0)], stroke);
        ui.painter().line_segment([c + vec2(-2.0, 2.0), c + vec2(2.0, -2.0)], stroke);
    }
    let text_x = x + 16.0 + m::ICON_GAP;
    let color = if row.dim { p.text_tertiary } else { p.text };
    let font = TextStyle::Body.resolve(ui.style());
    let painter = ui.painter().with_clip_rect(inner.shrink2(vec2(2.0, 0.0)));
    painter.text(pos2(text_x, inner.center().y), Align2::LEFT_CENTER, &row.name, font, color);

    let path = row.path.to_path_buf();
    let mut action = None;
    if resp.clicked() && !current {
        action = Some(SideAction::Go(path.clone()));
    } else if resp.middle_clicked() {
        action = Some(SideAction::GoNewTab(path.clone()));
    }
    let pinned = env.settings.pinned_folders.iter().any(|x| case.eq(x, &path.to_string_lossy()));
    resp.context_menu(|ui| {
        let mut item = |ui: &mut Ui, label: &str, a: SideAction| {
            if ui.button(label).clicked() {
                action = Some(a);
                ui.close();
            }
        };
        item(ui, t("Open"), SideAction::Go(path.clone()));
        item(ui, t("Open in new tab"), SideAction::GoNewTab(path.clone()));
        item(ui, t("Open in new window"), SideAction::NewWindow(path.clone()));
        ui.separator();
        match section {
            Section::Favorites => item(ui, t("Remove from favorites"), SideAction::RemoveFavorite(path.clone())),
            _ if pinned => item(ui, t("Unpin from navigation pane"), SideAction::Unpin(path.clone())),
            _ => item(ui, t("Pin to navigation pane"), SideAction::Pin(path.clone())),
        }
        match row.network {
            Some((false, Some(remote))) => {
                ui.separator();
                item(ui, t("Reconnect"), SideAction::Reconnect(path.clone(), remote.to_owned()));
            }
            Some((true, _)) => {
                ui.separator();
                item(ui, t("Disconnect"), SideAction::Disconnect(path.clone()));
            }
            _ => {}
        }
    });
    let mut tip = row.path.to_string_lossy().into_owned();
    if let Some((_, Some(remote))) = row.network {
        tip.push('\n');
        tip.push_str(remote);
    }
    if row.unreachable {
        tip.push('\n');
        tip.push_str(t("Not reachable"));
    } else if row.network.is_some_and(|(connected, _)| !connected) {
        tip.push('\n');
        tip.push_str(t("Disconnected"));
    }
    resp.on_hover_text(tip);
    (action, rect)
}
