//! What the character does: a step of movement (keys or click-to-move, the parts of a large folder joined at their
//! ends), interacting (E opens the file stood at, an archive is looked into, a stack fans out; ↑ enters the house
//! in front, a house with bars tells why it is locked; both take the ways at the ends), tagging (the tag key, or a
//! jump straight up rings the bell over a file while the bells are shown: the item joins or leaves the selection,
//! nothing else happens to it; held down, the tag key brushes the same state onto every item the character comes to),
//! picking files up and dropping or throwing them away, the panels, the context menu and leaving the view. Keys,
//! clicks, panels and commands all end in an [`Act`]. Entering closes a short circle around the character before
//! the next level, skipped with reduced motion.

use super::auto::Arrival;
use super::camera::Transition;
use super::hud::Rang;
use super::player::{Brush, PoseKind};
use super::{LevelEnd, Overlay, Plat, Then};
use crate::model::{Action, Exhibit, Facing, HouseKind};
use crate::model::{FILE_W, GROUND, WAY_REACH, WAY_UP_X};
use crate::theme as tp;
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::path::Place;
use filemar_fs::transfer::TransferMode;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_ui_base::geom::V2;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut};
use gpui::App;

/// What the user asked the view to do (a key, a click, a panel's row or button, a command).
pub(crate) enum Act {
    /// E: the file stood at.
    Interact,
    /// ↑: the house in front.
    Enter,
    /// Tags the highlighted item.
    Tag,
    /// Shows or hides the bells over the files.
    ToggleBells,
    /// Ctrl+← / Ctrl+→: runs to the previous or next file (from where a run already going ends).
    Dash(Facing),
    /// The pick-up key: the item stood at (all tagged ones when it is tagged); at no item the backpack is dropped,
    /// as a copy or a move.
    PickUp(TransferMode),
    /// Puts the selection (else the highlighted item) into the backpack.
    Take,
    /// Empties the backpack here, as a copy or a move.
    Drop(TransferMode),
    /// Throws files away into the trash.
    Discard,
    /// Empties the backpack (nothing happens to the files).
    LetGo,
    /// Opens a panel over the level; the same panel again closes it.
    Open(Overlay),
    /// Up to the parent folder.
    Parent,
    /// Back to the view the tab had before.
    Leave,
    /// Puts the character at a list item, or at a list row.
    WarpTo(ItemIx),
    WarpPos(Row),
    /// Goes to another folder.
    Navigate(Place),
    /// The context menu at a point: of an item (selected first), or of the folder.
    Context(Option<ItemIx>, V2),
    /// Nothing (a click that only closed a panel).
    None,
}

impl Plat {
    /// Does `act`.
    pub(crate) fn act(&mut self, vcx: &mut ViewMut<'_>, act: Act, cx: &mut App) {
        match act {
            Act::Interact => self.interact(vcx, cx),
            Act::Enter => self.go_in(vcx, cx),
            Act::Tag => {
                match self.course.focus_item(&vcx.read()) {
                    Some(item) => {
                        self.exhibits.toggle(vcx, item);
                        self.player.pose(PoseKind::Tag);
                        // Held down, the key goes on tagging (or untagging) what the character comes to.
                        self.player.brush = Some(Brush::after(self.exhibits.all_selected(&vcx.read(), item)));
                    }
                    None => {
                        self.player.brush = Some(Brush::Tags);
                        self.screen.toast(vcx, t("plat.nothing_to_tag").to_owned());
                    }
                }
                vcx.notify();
            }
            Act::Dash(facing) => {
                let from = self.player.auto.map_or(self.player.body.x(), |goal| goal.x);
                if let Some(o) = self.course.level.object_beyond(from, facing, tp::DASH_GAP) {
                    let (x, item) = (o.x, vcx.core.content().named_ref(o.item));
                    self.player.run_to(x, Some(item), Arrival::Select);
                    self.screen.moved_once = true;
                }
                vcx.notify();
            }
            Act::ToggleBells => {
                self.course.bells = self.course.bells.toggled();
                self.screen.toast(vcx, self.course.bells.toast().to_owned());
                vcx.notify();
            }
            Act::PickUp(mode) => {
                let items = {
                    let r = vcx.read();
                    match self.course.at_item(&r) {
                        Some(item) if r.core.sel().is_selected(item) => {
                            Some(r.core.sel().in_order(r.core.shown().view()).collect())
                        }
                        Some(item) => Some(self.exhibits.members(&r, item)),
                        None => None,
                    }
                };
                match items {
                    Some(items) => self.take(vcx, items),
                    None if !self.pack.carried.is_empty() => self.drop(vcx, mode, cx),
                    None => self.screen.toast(vcx, t("plat.nothing_to_pick_up").to_owned()),
                }
                vcx.notify();
            }
            Act::Take => {
                let items = {
                    let r = vcx.read();
                    let items: Vec<ItemIx> = r.core.sel().in_order(r.core.shown().view()).collect();
                    match self.course.focus_item(&r) {
                        Some(item) if items.is_empty() => self.exhibits.members(&r, item),
                        _ => items,
                    }
                };
                self.take(vcx, items);
                vcx.notify();
            }
            Act::Drop(mode) => self.drop(vcx, mode, cx),
            Act::Discard => self.discard(vcx),
            Act::LetGo => {
                self.pack.empty();
                self.screen.toast(vcx, t("plat.backpack_emptied").to_owned());
                vcx.notify();
            }
            Act::Open(overlay) => {
                self.player.release_keys();
                self.screen.open(overlay);
                self.screen.refresh_list(vcx, cx);
                vcx.notify();
            }
            Act::Parent => {
                if vcx.core.parent(true).is_none() {
                    self.screen.toast(vcx, t("plat.top_level").to_owned());
                    return vcx.notify();
                }
                self.go(vcx, Then::Parent);
            }
            Act::Leave => {
                self.screen.overlay = Overlay::None;
                let mode = self
                    .back_to
                    .filter(|&m| m != crate::MODE)
                    .unwrap_or(filemar_core::settings::ClassicMode::Details.id());
                vcx.request(ListRequest::SetMode(mode));
            }
            Act::WarpTo(item) => {
                if let Some(pos) = filemar_fs::listing::row_of(vcx.core.shown().view(), item) {
                    self.warp_to_pos(vcx, pos);
                }
            }
            Act::WarpPos(pos) => self.warp_to_pos(vcx, pos),
            Act::Navigate(place) => vcx.request(ListRequest::Navigate { place, reselect: None }),
            Act::Context(item, at) => {
                match item {
                    Some(item) if vcx.core.sel().is_selected(item) => vcx.core.select().set_cursor(Some(item)),
                    Some(item) => {
                        vcx.core.select().clear();
                        self.exhibits.toggle(vcx, item);
                    }
                    None => vcx.core.select().clear(),
                }
                vcx.emit(ViewEvent::ContextMenu(at.to_point()));
                vcx.notify();
            }
            Act::None => {}
        }
    }

    /// Moves the character for the time since the last frame; returns whether the next frame moves on.
    pub(super) fn step(&mut self, vcx: &mut ViewMut<'_>, now: f64) -> bool {
        // Held by the mouse, the character does not move by itself.
        if self.player.lifted.is_some() {
            self.player.last = Some(now);
            return false;
        }
        if self.camera.transition.is_some() {
            if let Some(then) = self.camera.closed(now) {
                self.then(vcx, then);
            }
            self.player.last = Some(now);
            return true;
        }
        let dt = self.player.last.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let mut input = self.player.key_input();
        if input.dir.is_some() || input.jump_pressed {
            self.player.auto = None;
            self.screen.moved_once = true;
        } else if let Some(auto) = self.player.auto_input(vcx, &self.course, now) {
            input = auto;
        }
        let y_before = self.player.body.y();
        let ev = self.player.body.step(&self.course.level, input, dt);
        if let Some(k) = self.course.bells.rung(&self.course.level, y_before, &self.player.body) {
            let item = self.course.level[k].item;
            self.exhibits.toggle(vcx, item);
            self.screen.rang = Some(Rang { item: vcx.core.content().item_ref(item), at: now });
        }
        if let Some(item) = self.player.pending_use.take() {
            self.use_aimed(vcx, item);
        }
        let part = self.course.part;
        let beside = match ev.edge {
            Some(Facing::Right) => part.next(vcx.core.shown().view().len()).map(|next| (next, LevelEnd::Start)),
            Some(Facing::Left) => part.prev().map(|prev| (prev, LevelEnd::End)),
            None => None,
        };
        if let Some((part, at)) = beside {
            self.show_part(vcx, part, at);
        }
        // The fanned stack gathers again once the character is a slot away from its files.
        if let Some(fanned) = self.course.fanned_range() {
            let x = self.player.body.x();
            if x < fanned.x0 - FILE_W * tp::GATHER_SLOTS || x > fanned.x1 + FILE_W * tp::GATHER_SLOTS {
                self.exhibits.fanned = None;
                self.rebuild(vcx);
            }
        }
        let b = self.player.body;
        let at = if b.grounded() { self.course.level.object_at(b.x(), b.y()) } else { self.course.at };
        let house = self.course.level.house_at(b.x());
        if (at, house) != (self.course.at, self.course.house) {
            (self.course.at, self.course.house) = (at, house);
            if let Some(item) = self.course.focus_item(&vcx.read()) {
                if let Some(brush) = self.player.brush {
                    self.exhibits.set_all(vcx, item, brush.tags());
                }
                vcx.core.select().set_cursor(Some(item));
            }
        }
        let ringing = self.screen.rang.is_some_and(|r| ((now - r.at) as f32) < tp::RING);
        let moving = !b.resting() || self.player.auto.is_some() || self.player.moves_by_key() || ringing;
        self.player.last = moving.then_some(now);
        moving
    }

    /// What a closed door transition leads to.
    pub(super) fn then(&mut self, vcx: &mut ViewMut<'_>, then: Then) {
        match then {
            Then::Enter(place) => vcx.request(ListRequest::Navigate { place, reselect: None }),
            Then::Parent => {
                self.course.came_from = vcx.core.place().cloned();
                vcx.request(ListRequest::GoUp);
            }
        }
        vcx.notify();
    }

    /// E: takes a way at either end, else opens the file stood at; in front of a house only, says that ↑ enters.
    fn interact(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        if self.camera.transition.is_some() {
            return;
        }
        self.player.pose(PoseKind::Interact);
        if self.take_way(vcx, cx) {
            return vcx.notify();
        }
        let (at, house) = {
            let r = vcx.read();
            (self.course.at_item(&r), self.course.house_item(&r))
        };
        match (at, house) {
            (Some(item), _) => self.use_aimed(vcx, item),
            (None, Some(house)) => {
                let name = vcx.display_name(house).to_owned();
                let key = self.prefs.key_label(Action::Enter);
                self.screen.toast(vcx, tf!("plat.enter_with", key, name));
            }
            (None, None) => self.screen.toast(vcx, t("plat.nothing_here").to_owned()),
        }
        vcx.notify();
    }

    /// ↑: takes a way at either end, else enters the house in front.
    fn go_in(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        if self.camera.transition.is_some() {
            return;
        }
        self.player.pose(PoseKind::Interact);
        if self.take_way(vcx, cx) {
            return vcx.notify();
        }
        match self.course.house_item(&vcx.read()) {
            Some(house) => self.use_aimed(vcx, house),
            None => self.screen.toast(vcx, t("plat.no_house_here").to_owned()),
        }
        vcx.notify();
    }

    /// Takes the way up or on when the character stands on the ground at one; returns whether it did.
    fn take_way(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) -> bool {
        let b = self.player.body;
        if !b.grounded() || b.y() < GROUND - 0.01 {
            return false;
        }
        let part = self.course.part;
        if (b.x() - WAY_UP_X).abs() < WAY_REACH {
            match part.prev() {
                Some(prev) => self.show_part(vcx, prev, LevelEnd::End),
                None => self.act(vcx, Act::Parent, cx),
            }
            return true;
        }
        if (b.x() - self.course.level.way_on_x()).abs() < WAY_REACH {
            if let Some(next) = part.next(vcx.core.shown().view().len()) {
                self.show_part(vcx, next, LevelEnd::Start);
            } else if let Some(next) = self.watch.next_folder() {
                self.go(vcx, Then::Enter(next));
            } else {
                self.screen.toast(vcx, t("plat.end_of_level").to_owned());
            }
            return true;
        }
        false
    }

    /// Enters folder `item`'s house, fans a stack out, or opens the file (an archive is looked into like a folder,
    /// read-only).
    pub(super) fn use_aimed(&mut self, vcx: &mut ViewMut<'_>, item: ItemIx) {
        if let Some(n) = self.exhibits.gathered(&vcx.read(), item).map(|stack| stack.len()) {
            // The stack fans out (the one fanned before gathers again).
            self.exhibits.fanned = Some(vcx.core.content().item_ref(item));
            self.rebuild(vcx);
            return self.screen.toast(vcx, tn!("plat.fanned_out", n, n));
        }
        let (file, place) = (vcx.item_location(item), vcx.item_place(item));
        let name = vcx.display_name(item).to_owned();
        let exhibit = stage!(self).exhibit(&vcx.read(), item);
        match (exhibit, place) {
            (Exhibit::House(HouseKind::Gate), _) => self.screen.toast(vcx, tf!("plat.locked_gate", name)),
            (Exhibit::House(HouseKind::Loop), Some(place)) => {
                self.screen.toast(vcx, tf!("plat.loop_portal", name));
                self.go(vcx, Then::Enter(place));
            }
            (Exhibit::House(HouseKind::Door | HouseKind::Portal), Some(place)) => {
                self.go(vcx, Then::Enter(place));
            }
            (Exhibit::House(HouseKind::Loop | HouseKind::Door | HouseKind::Portal), None) => {}
            // An archive is looked into like a folder (a file on a server is no place).
            (Exhibit::File(_) | Exhibit::Problem(_), Some(place @ Place::Archive(_))) => {
                self.go(vcx, Then::Enter(place));
            }
            (Exhibit::File(_) | Exhibit::Problem(_), _) => {
                let Some(file) = file else { return };
                if vcx.core.place_is(Place::items_local)
                    && let Some(path) = file.item_path()
                {
                    vcx.emit(ViewEvent::Opened(vec![path]));
                }
                vcx.request(ListRequest::OpenFiles(vec![file]));
                self.screen.toast(vcx, tf!("plat.opening", name));
            }
        }
    }

    /// Starts the door transition towards `then` (at once with reduced motion).
    pub(super) fn go(&mut self, vcx: &mut ViewMut<'_>, then: Then) {
        self.player.auto = None;
        self.player.release_keys();
        if self.prefs.motion.transitions_off() {
            return self.then(vcx, then);
        }
        self.camera.transition = Some(Transition { started: filemar_ui_base::anim::now(), then });
        vcx.notify();
    }

    /// Puts `items` into the backpack.
    fn take(&mut self, vcx: &mut ViewMut<'_>, items: Vec<ItemIx>) {
        let taken = self.pack.take(vcx, items);
        self.player.pose(PoseKind::Interact);
        self.screen.toast(vcx, tn!("plat.picked_up", taken, taken));
    }

    /// Empties the backpack into the house in front (its subfolder), else into the shown folder: copies its files,
    /// or moves them.
    fn drop(&mut self, vcx: &mut ViewMut<'_>, mode: TransferMode, cx: &mut App) {
        let house = {
            let r = vcx.read();
            self.course.house_item(&r).map(|h| (h, stage!(self).house_kind(&r, h)))
        };
        match self.pack.drop(vcx, house, mode) {
            Ok(dropped) => {
                self.player.pose(PoseKind::Interact);
                self.screen.toast_undoable(vcx, &dropped, cx);
            }
            Err(refusal) => self.screen.toast(vcx, refusal.to_string()),
        }
        vcx.notify();
    }

    /// The throw-away key and command: the backpack's files, else the selection, else the item stood at.
    fn discard(&mut self, vcx: &mut ViewMut<'_>) {
        let focus = {
            let r = vcx.read();
            self.course.focus_item(&r).map(|i| self.exhibits.members(&r, i)).unwrap_or_default()
        };
        if let Some(refusal) = self.pack.discard(vcx, focus) {
            self.screen.toast(vcx, refusal.to_string());
            vcx.notify();
        }
    }
}
