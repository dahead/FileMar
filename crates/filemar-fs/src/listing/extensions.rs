//! Interned lowercase file extensions. A folder has few distinct extensions, so sorting by type compares
//! small integers (via [`Extensions::ranks`]) instead of strings.

use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Extensions {
    /// Id -> extension; id 0 is the empty extension.
    names: Vec<Box<str>>,
    ids: HashMap<Box<str>, u16>,
}

impl Default for Extensions {
    fn default() -> Self {
        Self { names: vec!["".into()], ids: HashMap::from([("".into(), 0)]) }
    }
}

impl Extensions {
    /// Id for `ext` (lowercase, without dot). Allocates only for an extension not seen before. When the
    /// 65,535 ids are used up (pathological folders), further extensions share the last id.
    pub(crate) fn intern(&mut self, ext: &str) -> u16 {
        if let Some(&id) = self.ids.get(ext) {
            return id;
        }
        if self.names.len() >= u16::MAX as usize {
            return u16::MAX - 1;
        }
        let id = self.names.len() as u16;
        self.names.push(ext.into());
        self.ids.insert(ext.into(), id);
        id
    }

    pub fn name(&self, id: u16) -> &str {
        self.names.get(id as usize).map_or("", |s| s)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.len() <= 1
    }

    /// Adds all extensions of `other`; returns the mapping from `other`'s ids to ids in `self`.
    pub fn merge(&mut self, other: &Extensions) -> Vec<u16> {
        other.names.iter().map(|n| self.intern(n)).collect()
    }

    /// Alphabetical rank per id: comparing `ranks[a]` and `ranks[b]` orders extensions by name.
    pub fn ranks(&self) -> Vec<u16> {
        let mut order: Vec<u16> = (0..self.names.len()).map(|i| i as u16).collect();
        order.sort_unstable_by(|&a, &b| self.names[a as usize].cmp(&self.names[b as usize]));
        let mut ranks = vec![0; order.len()];
        for (rank, id) in order.into_iter().enumerate() {
            ranks[id as usize] = rank as u16;
        }
        ranks
    }
}
