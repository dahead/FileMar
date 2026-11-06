//! The navigation bar below the tabs: back, forward and up buttons, the address bar and refresh. The address bar
//! shows the folder as breadcrumbs ([`crumbs`]) with a subfolder picker behind every chevron ([`picker`]); a click on
//! its free space (or Ctrl+L) turns it into a text field. The drop-down at its right end lists recent folders.

mod crumbs;
mod picker;

use crate::commands::{Cmd, Command};
use crate::theme::{self, Palette, metrics as m};
use egui::text::{CCursor, CCursorRange};
use egui::{Color32, Key, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use filemar_core::i18n::t;
use filemar_platform::Platform;
use std::path::{Path, PathBuf};

pub enum NavAction {
    Back,
    Forward,
    Up,
    Refresh,
    Go(PathBuf),
    GoNewTab(PathBuf),
}

pub struct NavEnv<'a> {
    pub platform: &'static dyn Platform,
    pub palette: &'static Palette,
    pub folder: &'a Path,
    pub can_back: bool,
    pub can_forward: bool,
    pub can_up: bool,
    pub show_hidden: bool,
    /// Recently visited folders, newest first (without the current one).
    pub recent: Vec<&'a str>,
}

struct Edit {
    text: String,
    focused: bool,
}

#[derive(Default)]
pub struct NavBar {
    edit: Option<Edit>,
    crumbs: crumbs::Crumbs,
    picker: picker::Picker,
    open_recent: bool,
}

#[derive(Clone, Copy)]
enum Glyph {
    Back,
    Forward,
    Up,
    Refresh,
    Down,
}

impl NavBar {
    /// Turns the address bar into a text field with the whole path selected (Ctrl+L, new tab).
    pub fn begin_edit(&mut self, folder: &Path) {
        self.edit = Some(Edit { text: folder.to_string_lossy().into_owned(), focused: false });
    }

    /// The address is being typed.
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Back to the breadcrumbs without going anywhere.
    pub fn end_edit(&mut self) {
        self.edit = None;
    }

    /// Opens the recent folders drop-down (Alt+Down).
    pub fn open_recent(&mut self) {
        self.open_recent = true;
    }

    pub fn show(&mut self, ui: &mut Ui, env: &NavEnv) -> Option<NavAction> {
        let rect = ui.max_rect();
        let p = env.palette;
        let mut action = None;
        let mut x = rect.left() + 8.0;
        let cy = rect.center().y;
        let buttons = [
            (Glyph::Back, env.can_back, Cmd::Back, "Back", NavAction::Back),
            (Glyph::Forward, env.can_forward, Cmd::Forward, "Forward", NavAction::Forward),
            (Glyph::Up, env.can_up, Cmd::ParentFolder, "Up to the parent folder", NavAction::Up),
        ];
        for (glyph, enabled, cmd, tip, on_click) in buttons {
            let r = Rect::from_center_size(pos2(x + m::NAV_BUTTON / 2.0, cy), vec2(m::NAV_BUTTON, m::NAV_BUTTON));
            if icon_button(ui, r, glyph, enabled, &tooltip(ui, t(tip), cmd), p) {
                action = Some(on_click);
            }
            x += m::NAV_BUTTON + 2.0;
        }
        let refresh = Rect::from_center_size(
            pos2(rect.right() - 8.0 - m::NAV_BUTTON / 2.0, cy),
            vec2(m::NAV_BUTTON, m::NAV_BUTTON),
        );
        if icon_button(ui, refresh, Glyph::Refresh, true, &tooltip(ui, t("Refresh"), Cmd::Refresh), p) {
            action = Some(NavAction::Refresh);
        }
        let address = Rect::from_min_max(
            pos2(x + 6.0, cy - m::CONTROL_HEIGHT / 2.0),
            pos2(refresh.left() - 6.0, cy + m::CONTROL_HEIGHT / 2.0),
        );
        if address.width() < 40.0 {
            return action;
        }
        let editing = self.edit.is_some();
        let border = if editing { p.accent } else { p.divider };
        ui.painter().rect_filled(address, m::RADIUS_CONTROL, p.content);
        ui.painter().rect_stroke(address, m::RADIUS_CONTROL, Stroke::new(1.0, border), egui::StrokeKind::Inside);
        if editing {
            return self.edit_field(ui, address, env).or(action);
        }
        // Free space of the address bar: switch to editing. Added first, so the crumbs lie on top of it.
        let free = ui.interact(address, ui.scope_id().with("address_free"), Sense::click());
        if free.clicked() {
            self.begin_edit(env.folder);
        }
        free.on_hover_cursor(egui::CursorIcon::Text);
        let down = Rect::from_min_max(pos2(address.right() - 26.0, address.top() + 1.0), address.max - vec2(1.0, 1.0));
        if let Some(a) = self.recent_button(ui, down, env) {
            action = Some(a);
        }
        let area = Rect::from_min_max(address.min + vec2(4.0, 1.0), pos2(down.left() - 2.0, address.bottom() - 1.0));
        let crumb_action = self.crumbs.show(ui, area, env, &mut self.picker);
        crumb_action.or(action)
    }

    fn edit_field(&mut self, ui: &mut Ui, address: Rect, env: &NavEnv) -> Option<NavAction> {
        let edit = self.edit.as_mut()?;
        let id = ui.scope_id().with("address_edit");
        let inner = address.shrink2(vec2(8.0, 0.0));
        let mut child = ui
            .new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let field = egui::TextEdit::singleline(&mut edit.text)
            .id(id)
            .frame(egui::Frame::NONE)
            .desired_width(inner.width())
            .hint_text(t("Type a path, e.g. ~/Documents"));
        let mut output = field.show(&mut child);
        if !edit.focused {
            edit.focused = true;
            output.response.request_focus();
            let len = edit.text.chars().count();
            output.state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(len))));
            output.state.store(ui.ctx(), id);
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if escape {
            self.edit = None;
            return None;
        }
        if output.response.lost_focus() {
            let text = std::mem::take(&mut edit.text);
            self.edit = None;
            if enter && !text.trim().is_empty() {
                return Some(NavAction::Go(expand(text.trim(), env.folder)));
            }
        }
        None
    }

    fn recent_button(&mut self, ui: &mut Ui, rect: Rect, env: &NavEnv) -> Option<NavAction> {
        let resp = ui.interact(rect, ui.scope_id().with("nav_recent"), Sense::click());
        paint_hover(ui, rect, &resp, true, env.palette, env.palette.content);
        glyph(ui, rect.center(), Glyph::Down, env.palette.text_secondary);
        if std::mem::take(&mut self.open_recent) {
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
        }
        let mut action = None;
        egui::Popup::menu(&resp).width(320.0).show(|ui| {
            ui.label(egui::RichText::new(t("Recent folders")).small().weak());
            if env.recent.is_empty() {
                ui.label(egui::RichText::new(t("No other folders visited yet")).weak());
            }
            for path in &env.recent {
                let r = ui.button(*path);
                if r.clicked() {
                    action = Some(NavAction::Go(PathBuf::from(path)));
                    ui.close();
                } else if r.middle_clicked() {
                    action = Some(NavAction::GoNewTab(PathBuf::from(path)));
                    ui.close();
                }
            }
        });
        resp.on_hover_text(tooltip(ui, t("Recent folders"), Cmd::RecentFolders));
        action
    }
}

/// "Back  Alt+Left" from the command registry.
fn tooltip(ui: &Ui, label: &str, cmd: Cmd) -> String {
    let _ = ui;
    match Command::get(cmd).shortcut_label() {
        Some(s) => format!("{label}  {s}"),
        None => label.to_owned(),
    }
}

/// A typed path: `~` is the home folder, a relative path is relative to the shown folder, quotes are dropped.
fn expand(text: &str, folder: &Path) -> PathBuf {
    let text = text.trim_matches('"');
    let path = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let home = std::env::home_dir().unwrap_or_default();
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(text),
    };
    if path.is_absolute() { path } else { folder.join(path) }
}

fn paint_hover(ui: &Ui, rect: Rect, resp: &egui::Response, enabled: bool, p: &Palette, base: Color32) {
    let fill = match (enabled, resp.is_pointer_button_down_on(), resp.hovered()) {
        (true, true, _) => theme::mix(base, p.text, 0.05),
        (true, false, true) => theme::mix(base, p.text, 0.09),
        _ => return,
    };
    ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
}

/// Icon-only button; returns true when clicked.
fn icon_button(ui: &mut Ui, rect: Rect, g: Glyph, enabled: bool, tip: &str, p: &Palette) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.scope_id().with(("nav", g as u8)), sense);
    paint_hover(ui, rect, &resp, enabled, p, p.layer);
    glyph(ui, rect.center(), g, if enabled { p.text } else { p.text_tertiary });
    resp.on_hover_text(tip).clicked()
}

fn glyph(ui: &Ui, c: Pos2, g: Glyph, color: Color32) {
    let painter = ui.painter();
    let stroke = Stroke::new(1.4, color);
    let s = 6.0;
    match g {
        Glyph::Back | Glyph::Forward => {
            let d = if matches!(g, Glyph::Back) { -1.0 } else { 1.0 };
            painter.line_segment([c + vec2(-s * d, 0.0), c + vec2(s * d, 0.0)], stroke);
            painter.line_segment([c + vec2(s * d, 0.0), c + vec2(s * d - 4.5 * d, -4.5)], stroke);
            painter.line_segment([c + vec2(s * d, 0.0), c + vec2(s * d - 4.5 * d, 4.5)], stroke);
        }
        Glyph::Up => {
            painter.line_segment([c + vec2(0.0, s), c + vec2(0.0, -s)], stroke);
            painter.line_segment([c + vec2(0.0, -s), c + vec2(-4.5, -s + 4.5)], stroke);
            painter.line_segment([c + vec2(0.0, -s), c + vec2(4.5, -s + 4.5)], stroke);
        }
        Glyph::Down => {
            painter.line_segment([c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0)], stroke);
            painter.line_segment([c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], stroke);
        }
        Glyph::Refresh => {
            let r = 5.5;
            let points: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = -0.6 + i as f32 / 20.0 * 5.0;
                    c + vec2(a.cos() * r, a.sin() * r)
                })
                .collect();
            let end = *points.last().unwrap_or(&c);
            painter.add(egui::Shape::line(points, stroke));
            let a = -0.6 + 5.0_f32;
            let tangent = vec2(-a.sin(), a.cos());
            let normal = vec2(a.cos(), a.sin());
            painter.line_segment([end, end - tangent * 4.0 + normal * 2.5], stroke);
            painter.line_segment([end, end - tangent * 4.0 - normal * 2.5], stroke);
        }
    }
}
