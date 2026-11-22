//! The search in the FSN view (`ViewMode::Fsn`): the filter and type-ahead move nothing; the matches stay bright
//! with the platforms they stand on and every platform on the way to them from the shown folder, everything else
//! fades, and the wires along those ways light up. One pass over the scene's road members and one walk up per
//! match, each platform walked through once, so a keystroke costs about one pass over the scene.

use super::scan::NONE;
use super::scene::Scene;

/// What a search found in a scene.
#[derive(Default, Debug)]
pub struct Found {
    /// Per block: it stays bright (a match, its platform, a platform on the way to one).
    pub bright: Vec<bool>,
    /// The road members (indices into [`Scene::members`]) whose wires lead towards a match.
    pub wires: Vec<u32>,
}

impl Scene {
    /// Fills `found` for the matching blocks `hits`; with no hits everything fades.
    pub fn find_ways(&self, hits: &[u32], found: &mut Found) {
        found.bright.clear();
        found.bright.resize(self.blocks.len(), false);
        found.wires.clear();
        // Per platform: the member whose wire arrives at it and the platform that wire comes from.
        let mut arrival = vec![(NONE, NONE); self.blocks.len()];
        for road in &self.roads {
            for i in road.members.0..road.members.1 {
                arrival[self.members[i as usize].block as usize] = (i, road.parent);
            }
        }
        let mut lit = vec![false; self.members.len()];
        for &hit in hits {
            found.bright[hit as usize] = true;
            let Some(group) = self.group_of(hit) else { continue };
            let mut platform = group.first;
            loop {
                found.bright[platform as usize] = true;
                let (member, from) = arrival[platform as usize];
                if member == NONE || std::mem::replace(&mut lit[member as usize], true) {
                    break;
                }
                found.wires.push(member);
                platform = from;
            }
        }
    }
}
