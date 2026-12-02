//! The search in the FSN view (mode `"Fsn"`): the filter and type-ahead move nothing; the matches stay bright
//! with the platforms they stand on and every platform on the way to them from the shown folder, everything else
//! fades, and the wires along those ways light up. One pass over the scene's road members and one walk up per
//! match, each platform walked through once, so a keystroke costs about one pass over the scene.

use super::scene::Scene;
use filemar_fs::tree::NONE;

/// What a search found in a scene.
#[derive(Default, Debug)]
pub(crate) struct Found {
    /// Per block: it stays bright (a match, its platform, a platform on the way to one).
    bright: Vec<bool>,
    /// The road members (indices into [`Scene::members`]) whose wires lead towards a match.
    wires: Vec<u32>,
}

impl Found {
    /// Forgets what was found: nothing fades.
    pub(crate) fn clear(&mut self) {
        self.bright.clear();
        self.wires.clear();
    }

    /// Block `b` fades: something was searched, and it neither matches nor leads to a match.
    pub(crate) fn faded(&self, b: u32) -> bool {
        self.bright.get(b as usize).is_some_and(|&bright| !bright)
    }

    /// The road members (indices into [`Scene::members`]) whose wires lead towards a match.
    pub(crate) fn wires(&self) -> &[u32] {
        &self.wires
    }

    /// Fills this for the matching blocks `hits` of `scene`; with no hits everything fades.
    pub(crate) fn find(&mut self, scene: &Scene, hits: &[u32]) {
        self.bright.clear();
        self.bright.resize(scene.blocks().len(), false);
        self.wires.clear();
        // Per platform: the member whose wire arrives at it and the platform that wire comes from.
        let mut arrival = vec![(NONE, NONE); scene.blocks().len()];
        for road in scene.roads() {
            for i in road.members.0..road.members.1 {
                arrival[scene.members()[i as usize].block as usize] = (i, road.parent);
            }
        }
        let mut lit = vec![false; scene.members().len()];
        for &hit in hits {
            self.bright[hit as usize] = true;
            let Some(group) = scene.group_of(hit) else { continue };
            let mut platform = group.first;
            loop {
                self.bright[platform as usize] = true;
                let (member, from) = arrival[platform as usize];
                if member == NONE || std::mem::replace(&mut lit[member as usize], true) {
                    break;
                }
                self.wires.push(member);
                platform = from;
            }
        }
    }
}
