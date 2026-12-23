//! What is seen while another project comes onto the desk ([`Exchange`]): the papers of the one before go, one shortly
//! after the other, and the new ones come to where they belong. [`Route`] says which way they take.

use crate::papers::{Content, Papers};
use crate::room::Thing;
use gpui::space::glam::{Affine3A, Vec3};
use gpui::space::{Object, Sheet};
use std::rc::Rc;

/// How fast papers get where they go: after 1 / this many seconds about two thirds of the way are gone.
pub(crate) const RATE: f32 = 9.0;

/// Papers that set off one after the other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wave {
    /// Seconds until the first one does, and from each to the next.
    pub(crate) first: f32,
    pub(crate) step: f32,
}

impl Wave {
    /// How much of its way (0 to 1) the paper at `index` has gone `age` seconds after the exchange began; `None` before
    /// it sets off.
    fn part(self, index: usize, age: f32) -> Option<f32> {
        /// So little of the way is not seen any more.
        const ARRIVED: f32 = 0.002;
        let gone = age - self.first - index as f32 * self.step;
        let left = (-gone * RATE).exp();
        (gone >= 0.0).then_some(if left < ARRIVED { 1.0 } else { 1.0 - left })
    }
}

/// The way papers take when they are exchanged.
pub(crate) struct Route {
    pub(crate) leaving: Wave,
    /// Where a paper goes that lies at the given place, and where one comes from.
    pub(crate) end: fn(Vec3) -> Vec3,
    pub(crate) coming: Wave,
    pub(crate) start: fn(Vec3) -> Vec3,
    /// Whether a thing is exchanged; the others stay as they are.
    pub(crate) takes: fn(&Thing) -> bool,
    /// What a leaving paper counts as.
    pub(crate) left: Thing,
}

/// The parts of one paper, the paper itself first.
type Parts = Vec<Object>;

pub(crate) struct Exchange {
    route: &'static Route,
    /// The time of the animation clock when it began.
    since: f64,
    leaving: Vec<Parts>,
    contents: Vec<(Sheet, Rc<Content>)>,
}

impl Exchange {
    /// Begins at the time `now`, with `before` as it was until then.
    pub(crate) fn new(route: &'static Route, before: &Papers, now: f64) -> Exchange {
        let mut papers: Vec<(&Thing, Parts)> = Vec::new();
        for (object, thing) in before.parts.iter().filter(|(_, thing)| (route.takes)(thing)) {
            match papers.iter_mut().find(|(of, _)| *of == thing) {
                Some((_, parts)) => parts.push(object.clone()),
                None => papers.push((thing, vec![object.clone()])),
            }
        }
        let leaving = papers.into_iter().map(|(_, parts)| parts).collect();
        Exchange { route, since: now, leaving, contents: before.contents.clone() }
    }

    /// The papers on their way at the time `now`, while `resting` is how the new ones are going to be; `None` when all
    /// have arrived.
    pub(crate) fn shown(&self, resting: &Papers, now: f64, revision: u64) -> Option<Papers> {
        let age = (now - self.since) as f32;
        let mut shown = Papers { revision, ..Papers::default() };
        let mut is_over = true;
        for (index, parts) in self.leaving.iter().enumerate() {
            let part = self.route.leaving.part(index, age).unwrap_or(0.0);
            if part < 1.0 {
                is_over = false;
                let from = middle(&parts[0]);
                let way = Affine3A::from_translation(((self.route.end)(from) - from) * part);
                shown.parts.extend(parts.iter().map(|object| (object.clone().moved(way), self.route.left.clone())));
            }
        }
        // The papers in the order they come, each with the way it still has to go.
        let mut coming: Vec<(&Thing, Option<Affine3A>)> = Vec::new();
        for (object, thing) in &resting.parts {
            if !(self.route.takes)(thing) {
                shown.parts.push((object.clone(), thing.clone()));
                continue;
            }
            let way = match coming.iter().find(|(of, _)| *of == thing) {
                Some((_, way)) => *way,
                None => {
                    let part = self.route.coming.part(coming.len(), age);
                    is_over &= part == Some(1.0);
                    let to = middle(object);
                    let way = part.map(|part| Affine3A::from_translation(((self.route.start)(to) - to) * (1.0 - part)));
                    coming.push((thing, way));
                    way
                }
            };
            shown.parts.extend(way.map(|way| (object.clone().moved(way), thing.clone())));
        }
        shown.contents = self.contents.iter().chain(&resting.contents).cloned().collect();
        (!is_over).then_some(shown)
    }
}

fn middle(object: &Object) -> Vec3 {
    object.placement.translation.into()
}
