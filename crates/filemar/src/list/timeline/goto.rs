//! Where the timeline goes and was: the history of jumps (zoom to fit, go to date, Home / End / T, overview
//! clicks), which Back and Forward walk before they leave the folder, like a browser's jumps within a page; where
//! a folder's timeline was left, remembered a moment after the view stops changing; and the "Go to date" field
//! (Ctrl+G) over the top of the view, which jumps to the period typed and zooms it to fit when items lie in it.

use super::super::FileList;
use super::super::geom::{Rect, v2};
use crate::shared::Shared;
use crate::theme::timeline as tm;
use crate::widgets::{InputEvent, TextInput};
use filemar_core::i18n::t;
use filemar_core::timeline::{Spot, goto};
use gpui::{AppContext as _, Context, Entity, Focusable as _, Subscription, Task, Window};

#[derive(Default)]
pub(super) struct NavState {
    back: Vec<Spot>,
    forward: Vec<Spot>,
    /// A spot waiting to be remembered for the folder, and the timer that remembers it.
    pending: Option<Spot>,
    save: Option<Task<()>>,
    /// The "Go to date" field: asked for, created on the next render, and why its text names no date.
    open: bool,
    field: Option<(Entity<TextInput>, Subscription)>,
    problem: Option<&'static str>,
}

impl NavState {
    /// Forgets the history (another folder).
    pub fn clear(&mut self) {
        self.back.clear();
        self.forward.clear();
        (self.pending, self.save) = (None, None);
    }
}

/// Whether two spots show the same (a zoom within 1 %).
fn same(a: Spot, b: Spot) -> bool {
    a.at == b.at && (a.zoom / b.zoom - 1.0).abs() < 0.01
}

impl FileList {
    /// Where the view is now, once it shows the folder's items.
    fn timeline_current_spot(&self) -> Option<Spot> {
        let tl = &self.timeline;
        let shown = tl.groups.span().is_some() && tl.spot_for.as_deref() == Some(self.folder.as_path());
        shown.then(|| tl.spot(tl.offset(&self.scroll)))
    }

    /// Remembers the view before a jump, so Back returns to it.
    pub(super) fn timeline_remember_jump(&mut self) {
        let Some(spot) = self.timeline_current_spot() else { return };
        let nav = &mut self.timeline.nav;
        if nav.back.last().is_none_or(|&last| !same(last, spot)) {
            nav.back.push(spot);
            if nav.back.len() > tm::HISTORY {
                nav.back.remove(0);
            }
        }
        nav.forward.clear();
    }

    /// Whether Back (`back`) or Forward has a jump of the timeline to undo.
    pub fn timeline_can_go(&self, back: bool) -> bool {
        let nav = &self.timeline.nav;
        self.is_timeline() && !if back { &nav.back } else { &nav.forward }.is_empty()
    }

    /// Back or Forward through the timeline's jumps; returns whether there was one.
    pub fn timeline_go(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        if !self.timeline_can_go(back) {
            return false;
        }
        let current = self.timeline_current_spot();
        let nav = &mut self.timeline.nav;
        let (from, to) = if back { (&mut nav.back, &mut nav.forward) } else { (&mut nav.forward, &mut nav.back) };
        let Some(target) = from.pop() else { return false };
        to.extend(current);
        let tl = &self.timeline;
        let off = tl.offset(&self.scroll);
        let s = tl.frame.screen_along(tl.layout.x_of(target.at), off, tl.layout.length);
        let middle = tl.middle();
        self.timeline_zoom_to(target.zoom, super::Anchor::Time(target.at), (s, middle), tm::JUMP_DURATION, cx);
        cx.notify();
        true
    }

    /// Remembers where the folder's timeline is a moment after the view stopped changing (called every frame).
    pub(super) fn timeline_spot_changed(&mut self, cx: &mut Context<Self>) {
        // Without remembered folders there is no place for it (the defaults never hold a spot).
        if self.look.fixed || !Shared::get(cx).settings.remember_folder_views || self.timeline.motion.is_some() {
            return;
        }
        let Some(spot) = self.timeline_current_spot() else { return };
        let stored = self.look.timeline.spot;
        let nav = &mut self.timeline.nav;
        if stored.is_some_and(|s| same(s, spot)) {
            (nav.pending, nav.save) = (None, None);
            return;
        }
        if nav.pending.is_some_and(|p| same(p, spot)) {
            return;
        }
        nav.pending = Some(spot);
        let delay = std::time::Duration::from_secs_f32(tm::SPOT_SAVE_DELAY);
        // A new timer drops the old one: the spot is saved once the view rests.
        nav.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |l, cx| l.timeline_save_spot(cx));
        }));
    }

    fn timeline_save_spot(&mut self, cx: &mut Context<Self>) {
        let nav = &mut self.timeline.nav;
        nav.save = None;
        let Some(spot) = nav.pending.take() else { return };
        if self.is_timeline() && self.timeline_current_spot().is_some() {
            self.edit_look(cx, |l| l.timeline.spot = Some(spot));
        }
    }

    /// Opens the "Go to date" field (Ctrl+G).
    pub fn timeline_open_goto(&mut self, cx: &mut Context<Self>) {
        if self.is_timeline() {
            self.timeline.nav.open = true;
            cx.notify();
        }
    }

    fn timeline_close_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nav = &mut self.timeline.nav;
        (nav.open, nav.field, nav.problem) = (false, None, None);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Creates the asked-for field, or drops it outside the timeline (called while rendering).
    pub(in crate::list) fn ensure_timeline_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let timeline = self.is_timeline();
        let nav = &mut self.timeline.nav;
        if !timeline || !nav.open {
            (nav.open, nav.field, nav.problem) = (false, None, None);
            return;
        }
        if nav.field.is_some() {
            return;
        }
        let input = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t("timeline.goto_placeholder")));
        let sub = cx.subscribe_in(&input, window, |list, input, event: &InputEvent, window, cx| match event {
            InputEvent::Submit => {
                let text = input.read(cx).text().to_owned();
                list.timeline_goto(&text, window, cx);
            }
            InputEvent::Cancel | InputEvent::Blur => list.timeline_close_goto(window, cx),
            InputEvent::Changed => {
                let text = input.read(cx).text().to_owned();
                let known = text.trim().is_empty() || parse(&text).is_some();
                list.timeline.nav.problem = (!known).then_some(filemar_core::tr_mark!("timeline.goto_unknown"));
                cx.notify();
            }
            InputEvent::Key(_) => {}
        });
        let focus = input.read(cx).focus_handle(cx);
        window.on_next_frame(move |window, cx| window.focus(&focus, cx));
        self.timeline.nav.field = Some((input, sub));
    }

    /// The field, where it goes (window coordinates) and why its text names no date.
    pub(in crate::list) fn timeline_goto_field(&self) -> Option<(&Entity<TextInput>, Rect, Option<&'static str>)> {
        let nav = &self.timeline.nav;
        let (input, _) = nav.field.as_ref()?;
        let band = self.timeline.frame.band;
        let w = tm::GOTO_W.min(band.width() - 2.0 * tm::SPACING);
        let r = Rect::from_min_size(v2(band.center().x - w / 2.0, band.top() + tm::SPACING), v2(w, tm::GOTO_H));
        Some((input, r, nav.problem))
    }

    /// Goes to the period `text` names: its items zoomed to fit, else its middle at the same zoom.
    fn timeline_goto(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((from, to)) = parse(text) else {
            self.timeline.nav.problem = Some(filemar_core::tr_mark!("timeline.goto_unknown"));
            return cx.notify();
        };
        self.timeline_close_goto(window, cx);
        let g = &self.timeline.groups;
        let r = g.between(from, to);
        if r.is_empty() {
            self.timeline_center_on(from + (to - from) / 2, cx);
        } else {
            let (a, z) = (g.times[r.start], g.times[r.end - 1]);
            self.timeline_fit_range(a, z, cx);
        }
    }
}

/// The period `text` names in the user's language.
fn parse(text: &str) -> Option<(i64, i64)> {
    let format = filemar_core::datetime::current();
    let months: [&str; 12] = std::array::from_fn(|m| format.month_name(m));
    goto::parse(text, &months, t("timeline.today"), filemar_core::datetime::now())
}
