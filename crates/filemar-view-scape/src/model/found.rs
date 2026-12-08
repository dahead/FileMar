//! The search in the FSN view (mode `"Fsn"`): the filter and type-ahead move nothing; the matches stay bright
//! with the platforms they stand on and every platform on the way to them from the shown folder, everything else
//! fades, and the wires along those ways light up. One pass over the scene's road members and one walk up per
//! match, each platform walked through once, so a keystroke costs about one pass over the scene.

use super::ids::{BlockId, MemberIx};
use super::scene::Scene;

/// What a search found in a scene.
#[derive(Default, Debug)]
pub(crate) struct Found {
    /// Per block: it stays bright (a match, its platform, a platform on the way to one).
    bright: Vec<bool>,
    /// The road members whose wires lead towards a match.
    wires: Vec<MemberIx>,
}

impl Found {
    /// Forgets what was found: nothing fades.
    pub(crate) fn clear(&mut self) {
        self.bright.clear();
        self.wires.clear();
    }

    /// Block `b` fades: something was searched, and it neither matches nor leads to a match.
    pub(crate) fn faded(&self, b: BlockId) -> bool {
        self.bright.get(b.index()).is_some_and(|&bright| !bright)
    }

    /// The road members whose wires lead towards a match.
    pub(crate) fn wires(&self) -> &[MemberIx] {
        &self.wires
    }

    /// Fills this for the matching blocks `hits` of `scene`; with no hits everything fades.
    pub(crate) fn find(&mut self, scene: &Scene, hits: &[BlockId]) {
        self.bright.clear();
        self.bright.resize(scene.blocks().len(), false);
        self.wires.clear();
        // Per platform: the member whose wire arrives at it and the platform that wire comes from.
        let mut arrival: Vec<Option<(MemberIx, BlockId)>> = vec![None; scene.blocks().len()];
        for (id, member, parent) in scene.members_by_id() {
            arrival[member.block.index()] = Some((id, parent));
        }
        let mut lit = vec![false; scene.member_count()];
        for &hit in hits {
            self.bright[hit.index()] = true;
            let Some(group) = scene.group_of(hit) else { continue };
            let mut platform = group.platform;
            loop {
                self.bright[platform.index()] = true;
                let Some((member, from)) = arrival[platform.index()] else { break };
                if std::mem::replace(&mut lit[member.index()], true) {
                    break;
                }
                self.wires.push(member);
                platform = from;
            }
        }
    }
}
