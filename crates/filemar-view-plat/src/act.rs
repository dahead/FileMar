//! What the character does: a step of movement (keys or the way it finds by itself to a goal, the parts of a large
//! folder joined at their ends), using what it stands at with one key (a file opens, an archive is looked into, a
//! stack fans out, a folder is entered, one with a grate tells why it is locked, a way at either end is taken),
//! tagging (the item joins or leaves the selection, nothing else happens to it; held down, the tag key brushes the
//! same state onto every item the character comes to), turning the order's direction around, picking files up and
//! dropping or throwing them away, the panels, the context menu and leaving the view. Keys, clicks, panels and
//! commands all end in an [`Act`]. Entering closes a short circle around the character before the next level, skipped
//! with reduced motion.

use super::camera::Transition;
use super::course::Stand;
use super::labels::WayOn;
use super::player::{Brush, PoseKind};
use super::{Overlay, Plat, Then};
use crate::model::{Arrangement, Climb, Exhibit, FILE_W, Facing, LevelEnd, OpeningKind, Placed, Spot};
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
    /// Uses what the character stands at.
    Interact,
    /// Tags the highlighted item.
    Tag,
    /// Turns around which way the items fill the storeys.
    Turn,
    /// Ctrl+← / Ctrl+→: goes to the previous or next item in the list's order (from where a run already going ends),
    /// with a filter to the previous or next match.
    Dash(Facing),
    /// Ctrl+↑ / Ctrl+↓: goes to the nearest item one storey up or down.
    Storey(Climb),
    /// Goes to the match the search dog leads to.
    FollowDog,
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
                self.screen.moved_once = true;
                self.dash(vcx, facing);
                vcx.notify();
            }
            Act::Storey(climb) => {
                self.screen.moved_once = true;
                let next = self.course.level.target_on_next_storey(self.heading(), climb);
                self.go_to_target(vcx, next);
                vcx.notify();
            }
            Act::FollowDog => {
                self.screen.moved_once = true;
                let goal = self.dog.goal(vcx, &self.course);
                self.go_to_target(vcx, goal);
                vcx.notify();
            }
            Act::Turn => {
                let Arrangement { storeys, direction } = self.course.arrangement;
                self.course.arrangement = Arrangement { storeys, direction: direction.turned() };
                self.screen.toast(vcx, super::labels::direction_text(direction.turned()).to_owned());
                self.rebuild(vcx);
                vcx.notify();
            }
            Act::PickUp(mode) => {
                let items = {
                    let r = vcx.read();
                    match self.course.focus_item(&r) {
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
        let pace = self.prefs.pace();
        let mut input = self.player.key_input(pace);
        if input.dir.is_some() || input.jump_pressed || input.climb.is_some() {
            self.player.auto = None;
            self.screen.moved_once = true;
        } else if let Some(auto) = self.player.auto_input(vcx, &self.course, (pace, dt), &mut self.puffs) {
            input = auto;
        }
        let ev = self.player.body.step(&self.course.level, input, dt);
        if let Some(down) = ev.landed {
            self.landings.land(&self.course.level, down, now, pace, &mut self.puffs);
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
        let b = self.player.body;
        // The fanned stack gathers again once the character has walked away from its files.
        if b.grounded() && self.course.level.near_fanned(b.spot(), FILE_W * tp::GATHER_SLOTS) == Some(false) {
            self.exhibits.fanned = None;
            self.rebuild(vcx);
        }
        self.look_around(vcx);
        let b = self.player.body;
        let moving = !b.resting() || self.player.auto.is_some() || self.player.moves_by_key();
        self.player.last = moving.then_some(now);
        moving
    }

    /// Notes what the character stands at now: it becomes the cursor, and the tag key held down tags it.
    fn look_around(&mut self, vcx: &mut ViewMut<'_>) {
        let b = self.player.body;
        let at = if b.grounded() { self.course.level.target_at(b.spot()) } else { self.course.at };
        if at != self.course.at {
            self.course.at = at;
            let placed = at.and_then(|at| self.course.level.placed(at));
            self.course.stand = placed.map(|t| Stand { item: vcx.core.content().named_ref(t.item), spot: t.spot });
            if let Some(item) = self.course.focus_item(&vcx.read()) {
                if let Some(brush) = self.player.brush {
                    self.exhibits.set_all(vcx, item, brush.tags());
                }
                vcx.core.select().set_cursor(Some(item));
            }
        }
    }

    /// Goes to `spot`, to item `item`, by itself.
    pub(super) fn go_to(&mut self, vcx: &ViewMut<'_>, spot: Spot, item: Option<ItemIx>) {
        self.player.go_to(spot, item.map(|item| vcx.core.content().named_ref(item)));
    }

    /// Goes to target `to`, if there is one.
    fn go_to_target(&mut self, vcx: &ViewMut<'_>, to: Option<Placed>) {
        if let Some(to) = to {
            self.go_to(vcx, to.spot, Some(to.item));
        }
    }

    /// Uses `item`, whose place is `spot`, at once: the character appears there without walking.
    pub(super) fn use_there(&mut self, vcx: &mut ViewMut<'_>, item: ItemIx, spot: Spot) {
        if self.course.focus_item(&vcx.read()) != Some(item) || !self.player.body.grounded() {
            self.player.appear_at(&self.course.level, spot, self.prefs.pace(), &mut self.puffs);
            self.look_around(vcx);
        }
        self.player.auto = None;
        vcx.core.select().set_cursor(Some(item));
        self.use_aimed(vcx, item);
    }

    /// Where the character is, or where it is going by itself.
    fn heading(&self) -> Spot {
        self.player.auto.as_ref().map_or(self.player.body.spot(), super::auto::Goal::spot)
    }

    /// Goes to the item before or after the one stood at (or gone to), with a filter to the match; from between the
    /// items, to the nearest one.
    fn dash(&mut self, vcx: &ViewMut<'_>, facing: Facing) {
        let from = self.heading();
        let level = &self.course.level;
        let here = level.target_at(from).and_then(|at| level.placed(at));
        let next = if self.finds.searching() {
            let pos = here.or_else(|| level.nearest(from)).map_or(self.course.part.first_row(), |t| t.pos);
            self.finds.beside(level, pos, facing)
        } else {
            match here {
                Some(here) => level.target_beside(here.pos, facing),
                None => level.nearest(from),
            }
        };
        self.go_to_target(vcx, next);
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

    /// Uses what the character stands at: a way at either end, else the item.
    fn interact(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        if self.camera.transition.is_some() {
            return;
        }
        self.player.pose(PoseKind::Interact);
        let b = self.player.body;
        let way = self.course.level.way_at(b.spot()).filter(|_| b.grounded());
        let item = self.course.focus_item(&vcx.read());
        match (way, item) {
            (Some(end), _) => self.take_way(vcx, end, cx),
            (None, Some(item)) => self.use_aimed(vcx, item),
            (None, None) => self.screen.toast(vcx, t("plat.nothing_here").to_owned()),
        }
        vcx.notify();
    }

    /// Takes the way at `end`: up or back to the part before, or on.
    fn take_way(&mut self, vcx: &mut ViewMut<'_>, end: LevelEnd, cx: &mut App) {
        match end {
            LevelEnd::Start => match self.course.part.prev() {
                Some(prev) => self.show_part(vcx, prev, LevelEnd::End),
                None => self.act(vcx, Act::Parent, cx),
            },
            LevelEnd::End => {
                let on = stage!(self).way_on(&vcx.read());
                match on {
                    WayOn::Part(next) => self.show_part(vcx, next, LevelEnd::Start),
                    WayOn::Folder(next) => self.go(vcx, Then::Enter(next)),
                    WayOn::Start => {
                        let start = self.course.level.way(LevelEnd::Start, self.player.body.y());
                        self.player.body.place_on(&self.course.level, start);
                        self.camera.cam = None;
                    }
                }
            }
        }
    }

    /// Enters folder `item`, fans a stack out, or opens the file (an archive is looked into like a folder,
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
            (Exhibit::Folder(OpeningKind::Gate), _) => self.screen.toast(vcx, tf!("plat.locked_gate", name)),
            (Exhibit::Folder(OpeningKind::Loop), Some(place)) => {
                self.screen.toast(vcx, tf!("plat.loop_portal", name));
                self.go(vcx, Then::Enter(place));
            }
            (Exhibit::Folder(OpeningKind::Pipe | OpeningKind::Portal), Some(place)) => {
                self.go(vcx, Then::Enter(place));
            }
            (Exhibit::Folder(OpeningKind::Loop | OpeningKind::Pipe | OpeningKind::Portal), None) => {}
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

    /// Empties the backpack into the folder stood at, else into the shown folder: copies its files,
    /// or moves them.
    fn drop(&mut self, vcx: &mut ViewMut<'_>, mode: TransferMode, cx: &mut App) {
        let folder = {
            let r = vcx.read();
            self.course.folder_item(&r).map(|i| (i, stage!(self).opening_kind(&r, i)))
        };
        match self.pack.drop(vcx, folder, mode) {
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
