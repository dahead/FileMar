//! The computer's page for the picture frames on the desk ([`Frames`]): how many there are, and the picture in each. A
//! picture is chosen among the files.

use super::Visit;
use super::files::change;
use super::look::Look;
use crate::editor::parts::Choice;
use crate::keeper::keeper;
use crate::model::{Frame, FrameCount};
use crate::prefs::{OfficePrefs, PREFS};
use crate::thumbnails::{ROOM_PIXELS, Viewer, thumbnails};
use filemar_fs::path::LocalPath;
use filemar_i18n::{t, tf};
use filemar_view::view_host::{Icon, ViewHost};
use gpui::{
    AnyElement, App, Context, EventEmitter, FontWeight, IntoElement, ObjectFit, ParentElement as _, Render,
    Styled as _, StyledImage as _, Window, div, img, px,
};

const BUTTON: f32 = 25.0;

pub(super) struct Frames {
    host: &'static dyn ViewHost,
    look: Look,
    /// What the thumbnails here are asked for by.
    thumbnails: Option<Viewer>,
}

/// Where the user wants to go from here.
impl EventEmitter<Visit> for Frames {}

impl Frames {
    pub(super) fn new(host: &'static dyn ViewHost, cx: &mut Context<Self>) -> Frames {
        Frames { host, look: Look::Light, thumbnails: Viewer::of_entity(host, cx) }
    }

    pub(super) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.look = look;
        cx.notify();
    }

    /// Puts `count` frames on the desk. A new one stands where there is room: meanwhile something else may have its
    /// place.
    fn set_count(&mut self, count: FrameCount, cx: &mut Context<Self>) {
        let before = keeper(cx).office(cx).frames.count;
        change(cx, |office| office.frames.count = count);
        let new: Vec<_> = count.frames().map(Frame::furnishing).filter(|thing| !before.is_there(*thing)).collect();
        if !new.is_empty() {
            let put = |prefs: &mut OfficePrefs| {
                for &thing in &new {
                    prefs.desk = prefs.desk.put(thing, prefs.desk.of(thing), count);
                }
            };
            self.host.change_views(cx, &mut |views| PREFS.change(views, put));
        }
        cx.notify();
    }

    fn head(&self, count: FrameCount, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = self.look.colors();
        let counts = FrameCount::all().map(|choice| {
            let set = cx.listener(move |this: &mut Self, _, _, cx| this.set_count(choice, cx));
            let chosen = if choice == count { Choice::Chosen } else { Choice::Open };
            let id = ("frame-count", usize::from(choice.count()));
            colors.inks.text_button(id, None, choice.count().to_string(), chosen, set).h(px(BUTTON))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(36.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(colors.line)
            .child(div().pr(px(6.0)).child(t("office.pc_frame_count")))
            .children(counts.collect::<Vec<_>>())
    }

    /// The thumbnail of the picture in each of `frames`.
    fn pictures(&self, frames: &[Frame], cx: &mut App) -> Vec<(Frame, Icon)> {
        let Some(viewer) = self.thumbnails else { return Vec::new() };
        let of = &keeper(cx).office(cx).frames;
        let file = |frame: &Frame| Some((*frame, of.picture(*frame)?.local()?.clone()));
        let files: Vec<(Frame, LocalPath)> = frames.iter().filter_map(file).collect();
        let paths: Vec<&LocalPath> = files.iter().map(|(_, path)| path).collect();
        let icons = thumbnails(&paths, ROOM_PIXELS, viewer, self.host, cx);
        files.iter().zip(icons).filter_map(|((frame, _), icon)| Some((*frame, icon?))).collect()
    }

    fn card(&self, frame: Frame, picture: Option<Icon>, cx: &mut Context<Self>) -> AnyElement {
        const HEIGHT: f32 = 190.0;
        const WIDEST: f32 = 300.0;
        let colors = self.look.colors();
        let inks = colors.inks;
        let index = usize::from(frame.number());
        let path = keeper(cx).office(cx).frames.picture(frame);
        let name = path.map(|path| path.name().map_or_else(|| path.to_string(), |name| name.into_owned()));
        let choose = cx.listener(move |_: &mut Self, _, _, cx| cx.emit(Visit::Picture(frame)));
        let choose = inks.text_button(("choose", index), None, t("office.pc_choose_picture"), Choice::Chosen, choose);
        let empty = name.is_some().then(|| {
            let empty = cx.listener(move |_: &mut Self, _, _, cx| change(cx, |office| office.frames.empty(frame)));
            inks.text_button(("empty", index), None, t("office.pc_remove_picture"), Choice::Open, empty).h(px(BUTTON))
        });
        let sight = div().flex().items_center().justify_center().h(px(HEIGHT)).w_full().bg(colors.line);
        let sight = match picture {
            Some(picture) => sight.child(img(picture.image).size_full().object_fit(ObjectFit::Contain)),
            None => sight.text_color(inks.soft).child(if name.is_some() { "" } else { t("office.pc_no_picture") }),
        };
        div()
            .flex_1()
            .min_w_0()
            .max_w(px(WIDEST))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(8.0))
            .rounded(px(6.0))
            .bg(colors.card)
            .border_1()
            .border_color(colors.card_edge)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(tf!("office.pc_frame", frame.number())))
            .child(sight)
            .child(div().h(px(18.0)).truncate().text_color(inks.soft).child(name.unwrap_or_default()))
            .child(div().flex().flex_wrap().gap(px(4.0)).child(choose.h(px(BUTTON))).children(empty))
            .into_any_element()
    }
}

impl Render for Frames {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = keeper(cx).office(cx).frames.count;
        let frames: Vec<Frame> = count.frames().collect();
        let mut pictures = self.pictures(&frames, cx);
        let mut picture_of = |frame: Frame| {
            let at = pictures.iter().position(|(of, _)| *of == frame)?;
            Some(pictures.swap_remove(at).1)
        };
        let cards: Vec<AnyElement> = frames.iter().map(|&frame| self.card(frame, picture_of(frame), cx)).collect();
        let hint = cards
            .is_empty()
            .then(|| div().p(px(6.0)).text_color(self.look.colors().inks.soft).child(t("office.pc_no_frames")));
        let cards = div().flex().items_start().gap(px(10.0)).p(px(12.0)).children(cards).children(hint);
        div().size_full().flex().flex_col().child(self.head(count, cx)).child(cards)
    }
}
