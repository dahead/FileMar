//! Nodes in a compact form: every text of a list in one string, the nodes as fixed-size records pointing into it.
//! The same form travels over the socket (no per-node allocation on either side) and is what filemar keeps for
//! shown children. A node that stands for a real file and was renamed in a list carries the file's new path as its
//! id (`real_is_id`).

use serde::{Deserialize, Serialize};

/// A text in [`NodeList::text`]: byte offset and length.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub len: u32,
}

/// One node; see `filemar_plugin_api::abi::FmNode`. Its texts are [`Span`]s of its list; 28 bytes.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeRec {
    pub id: Span,
    /// Empty: the id.
    pub label: Span,
    /// The node's values: `value_count` records from `first_value` in [`NodeList::values`].
    pub first_value: u32,
    /// The node's chain: its index in [`NodeList::chains`] plus one; 0: a child of the container.
    pub chain: u32,
    /// Index into [`NodeList::types`].
    pub node_type: u16,
    pub value_count: u8,
    /// `NODE_*` flags, [`IS_CONTAINER`] and [`REAL_IS_ID`].
    pub flags: u8,
}

/// [`NodeRec::flags`]: the node's type is a container (set by the host, which knows the plugin's node types; by
/// filemar for a folder of a path list).
pub const IS_CONTAINER: u8 = 0x40;
/// [`NodeRec::flags`]: the node's id is the full path of the real file it stands for (an item of a path list).
pub const REAL_IS_ID: u8 = 0x80;
/// The `NODE_*` flags a plugin sets.
const PLUGIN_FLAGS: u8 = !(IS_CONTAINER | REAL_IS_ID);

/// One value of a node; see `filemar_plugin_api::abi::FmValue`.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ValueRec {
    #[default]
    None,
    Text(Span),
    Number(i64),
}

/// One value of a node, its text borrowed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Value<'a> {
    #[default]
    None,
    Text(&'a str),
    Number(i64),
}

/// A chain of ids between a container and nodes that lie deeper: `count` spans from `first` in
/// [`NodeList::segments`]. Nodes that follow each other with the same chain share one.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChainRec {
    pub first: u32,
    pub count: u32,
}

/// Nodes with their texts in one string.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeList {
    pub text: String,
    pub nodes: Vec<NodeRec>,
    pub values: Vec<ValueRec>,
    /// The ids of the node types the nodes have, each once.
    pub types: Vec<Span>,
    pub chains: Vec<ChainRec>,
    pub segments: Vec<Span>,
}

/// What one node is made of besides its values and chain, borrowed (building a [`NodeList`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeParts<'a> {
    pub id: &'a str,
    pub label: &'a str,
    /// Id of its node type; empty for an item of a path list.
    pub node_type: &'a str,
    /// `NODE_*` flags and [`IS_CONTAINER`].
    pub flags: u8,
    /// The node stands for the real file whose path its id is.
    pub real_is_id: bool,
}

impl NodeList {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The text of `span`.
    pub fn str(&self, span: Span) -> &str {
        let start = span.start as usize;
        self.text.get(start..start + span.len as usize).unwrap_or_default()
    }

    pub fn id(&self, i: usize) -> &str {
        self.str(self.nodes[i].id)
    }

    /// The shown name: the label, else the id.
    pub fn label(&self, i: usize) -> &str {
        let n = &self.nodes[i];
        if n.label.len == 0 { self.str(n.id) } else { self.str(n.label) }
    }

    /// The `NODE_*` flags of node `i`.
    pub fn flags(&self, i: usize) -> u8 {
        self.nodes[i].flags & PLUGIN_FLAGS
    }

    /// Whether node `i` is a container.
    pub fn is_container(&self, i: usize) -> bool {
        self.nodes[i].flags & IS_CONTAINER != 0
    }

    /// Whether the id of node `i` is the path of the real file it stands for.
    pub fn real_is_id(&self, i: usize) -> bool {
        self.nodes[i].flags & REAL_IS_ID != 0
    }

    /// The id of the node type of node `i`; empty for an item of a path list.
    pub fn node_type(&self, i: usize) -> &str {
        self.types.get(usize::from(self.nodes[i].node_type)).map_or("", |&s| self.str(s))
    }

    /// The ids between the container and node `i`; none for a child of the container.
    pub fn chain(&self, i: usize) -> impl ExactSizeIterator<Item = &str> + Clone {
        let rec = self.chains.get((self.nodes[i].chain as usize).wrapping_sub(1));
        let (first, count) = rec.map_or((0, 0), |c| (c.first as usize, c.count as usize));
        self.segments.get(first..first + count).unwrap_or_default().iter().map(|&s| self.str(s))
    }

    /// Whether node `i` lies deeper than the container.
    pub fn has_chain(&self, i: usize) -> bool {
        self.nodes[i].chain != 0
    }

    /// Value `field` of node `i` (the fields of the container's profile, in order); none when it has fewer.
    pub fn value(&self, i: usize, field: usize) -> Value<'_> {
        let n = &self.nodes[i];
        if field >= usize::from(n.value_count) {
            return Value::None;
        }
        match self.values.get(n.first_value as usize + field) {
            Some(&ValueRec::Text(span)) => Value::Text(self.str(span)),
            Some(&ValueRec::Number(number)) => Value::Number(number),
            Some(ValueRec::None) | None => Value::None,
        }
    }

    /// The values of node `i`.
    pub fn values_of(&self, i: usize) -> impl ExactSizeIterator<Item = Value<'_>> + Clone {
        (0..usize::from(self.nodes[i].value_count)).map(move |f| self.value(i, f))
    }

    /// The chain's number for `chain` (0: none), reusing the chain pushed last when it is the same.
    fn push_chain<'c>(&mut self, chain: impl ExactSizeIterator<Item = &'c str> + Clone) -> u32 {
        if chain.len() == 0 {
            return 0;
        }
        if let Some(last) = self.chains.last() {
            let spans = &self.segments[last.first as usize..][..last.count as usize];
            if spans.len() == chain.len() && spans.iter().zip(chain.clone()).all(|(&s, c)| self.str(s) == c) {
                return self.chains.len() as u32;
            }
        }
        let first = self.segments.len() as u32;
        for segment in chain {
            let span = self.push_str(segment);
            self.segments.push(span);
        }
        self.chains.push(ChainRec { first, count: self.segments.len() as u32 - first });
        self.chains.len() as u32
    }

    /// The index of the node type `id` in [`NodeList::types`], added when the list has none of it yet. A list
    /// has few types, and nodes that follow each other mostly share one.
    fn push_type(&mut self, id: &str) -> u16 {
        if let Some(last) = self.nodes.last().map(|n| n.node_type)
            && self.types.get(usize::from(last)).is_some_and(|&s| self.str(s) == id)
        {
            return last;
        }
        if let Some(at) = self.types.iter().position(|&s| self.str(s) == id) {
            return at as u16;
        }
        let span = self.push_str(id);
        self.types.push(span);
        (self.types.len() - 1).min(usize::from(u16::MAX)) as u16
    }

    fn push_str(&mut self, s: &str) -> Span {
        if s.is_empty() {
            return Span::default();
        }
        let start = self.text.len() as u32;
        self.text.push_str(s);
        Span { start, len: s.len() as u32 }
    }

    /// Appends a child of the container, and its values.
    pub fn push<'c>(&mut self, parts: NodeParts<'_>, values: impl IntoIterator<Item = Value<'c>>) {
        self.push_deep(parts, values, [].into_iter());
    }

    /// Appends a node, its values (at most `u8::MAX`) and the chain between the container and it. The text grows
    /// beyond 4 GB only with absurd lists, which the limits on nodes and frames rule out first.
    pub fn push_deep<'c>(
        &mut self,
        parts: NodeParts<'_>,
        values: impl IntoIterator<Item = Value<'c>>,
        chain: impl ExactSizeIterator<Item = &'c str> + Clone,
    ) {
        let first_value = self.values.len() as u32;
        for value in values.into_iter().take(usize::from(u8::MAX)) {
            let rec = match value {
                Value::None => ValueRec::None,
                Value::Text(text) => ValueRec::Text(self.push_str(text)),
                Value::Number(number) => ValueRec::Number(number),
            };
            self.values.push(rec);
        }
        let node_type = self.push_type(parts.node_type);
        let id = self.push_str(parts.id);
        // The texts of an item of a path list are its path and its file name: stored once.
        let label = match parts.id.strip_suffix(parts.label) {
            Some(head) if !parts.label.is_empty() => {
                Span { start: id.start + head.len() as u32, len: parts.label.len() as u32 }
            }
            _ => self.push_str(parts.label),
        };
        let chain = self.push_chain(chain);
        let flags = (parts.flags & !REAL_IS_ID) | if parts.real_is_id { REAL_IS_ID } else { 0 };
        let value_count = (self.values.len() as u32 - first_value) as u8;
        self.nodes.push(NodeRec { id, label, first_value, chain, node_type, value_count, flags });
    }

    /// The parts of node `i`, borrowed from this list.
    pub fn parts(&self, i: usize) -> NodeParts<'_> {
        let n = &self.nodes[i];
        NodeParts {
            id: self.str(n.id),
            label: self.str(n.label),
            node_type: self.node_type(i),
            flags: n.flags & !REAL_IS_ID,
            real_is_id: n.flags & REAL_IS_ID != 0,
        }
    }

    /// Appends a copy of node `i` of `other`.
    pub fn push_from(&mut self, other: &NodeList, i: usize) {
        self.push_deep(other.parts(i), other.values_of(i), other.chain(i));
    }

    /// Replaces node `at` with a copy of node `i` of `other` (its texts are appended; the old ones stay in the
    /// arena until the list is read again).
    pub fn replace_from(&mut self, at: usize, other: &NodeList, i: usize) {
        self.push_from(other, i);
        if let Some(rec) = self.nodes.pop() {
            self.nodes[at] = rec;
        }
    }

    /// Room for `nodes` more nodes with `text` bytes of texts, exactly (no slack for large lists).
    pub fn reserve_exact(&mut self, nodes: usize, text: usize) {
        self.nodes.reserve_exact(nodes);
        self.text.reserve_exact(text);
    }

    /// Gives back what the list reserved beyond its contents.
    pub fn shrink_to_fit(&mut self) {
        self.text.shrink_to_fit();
        self.nodes.shrink_to_fit();
        self.values.shrink_to_fit();
        self.types.shrink_to_fit();
        self.chains.shrink_to_fit();
        self.segments.shrink_to_fit();
    }

    /// Moves the nodes of `other` to the end of this list.
    pub fn append(&mut self, other: NodeList) {
        if self.nodes.is_empty() && self.text.is_empty() {
            *self = other;
            return;
        }
        // The types of `other` under their numbers in this list.
        let types: Vec<u16> = other.types.iter().map(|&s| self.push_type_of(&other, s)).collect();
        let (text, values) = (self.text.len() as u32, self.values.len() as u32);
        let (chains, segments) = (self.chains.len() as u32, self.segments.len() as u32);
        let shift = |s: Span| if s.len == 0 { s } else { Span { start: s.start + text, len: s.len } };
        self.text.push_str(&other.text);
        self.values.extend(other.values.into_iter().map(|v| match v {
            ValueRec::Text(span) => ValueRec::Text(shift(span)),
            other => other,
        }));
        self.segments.extend(other.segments.into_iter().map(shift));
        self.chains.extend(other.chains.into_iter().map(|c| ChainRec { first: c.first + segments, ..c }));
        self.nodes.extend(other.nodes.into_iter().map(|n| NodeRec {
            id: shift(n.id),
            label: shift(n.label),
            first_value: n.first_value + values,
            chain: if n.chain == 0 { 0 } else { n.chain + chains },
            node_type: types.get(usize::from(n.node_type)).copied().unwrap_or_default(),
            ..n
        }));
    }

    /// The number of the type `span` of `other` in this list.
    fn push_type_of(&mut self, other: &NodeList, span: Span) -> u16 {
        let id = other.str(span);
        match self.types.iter().position(|&s| self.str(s) == id) {
            Some(at) => at as u16,
            None => {
                let span = self.push_str(id);
                self.types.push(span);
                (self.types.len() - 1).min(usize::from(u16::MAX)) as u16
            }
        }
    }

    /// Bytes a message takes for the list, a little more rather than less.
    pub fn wire_size(&self) -> usize {
        self.text.len()
            + 30
            + self.nodes.len() * 36
            + self.values.len() * 12
            + (self.types.len() + self.segments.len() + self.chains.len()) * 10
    }

    /// Heap bytes the list keeps.
    pub fn heap_bytes(&self) -> usize {
        self.text.capacity()
            + self.nodes.capacity() * size_of::<NodeRec>()
            + self.values.capacity() * size_of::<ValueRec>()
            + (self.types.capacity() + self.segments.capacity()) * size_of::<Span>()
            + self.chains.capacity() * size_of::<ChainRec>()
    }
}

/// What a container says about itself, the SDK's type as it is.
pub use filemar_plugin_api::Description;

/// What a node is; see `filemar_plugin_api::abi::FmNodeType`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeType {
    pub id: String,
    pub label: String,
    /// Icon id; empty: none.
    pub icon: String,
    /// `NODE_TYPE_*`.
    pub flags: u32,
    /// `ROLE_*`.
    pub role: u32,
    /// `CAN_*`.
    pub capabilities: u32,
    /// Icon id, or one of filemar's (`ICON_LINK`); empty: none.
    pub overlay: String,
    /// Ids of the node types the user can create in a container of this type.
    pub creates: Vec<String>,
}

/// One kind of value nodes carry; see `filemar_plugin_api::abi::FmField`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Field {
    pub id: String,
    pub title: String,
    pub description: String,
    /// `FIELD_TEXT` … `FIELD_CREATED`.
    pub kind: u32,
    pub width: u32,
    pub align: u32,
    /// `FIELD_*` flags.
    pub flags: u32,
}

/// How the children of a container are shown; see `filemar_plugin_api::abi::FmProfile`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    /// Ids of the plugin's fields: the columns after the label, and the order of a node's values.
    pub fields: Vec<String>,
    /// What a list sorts by on the first show: a field's id or `SORT_BY_LABEL`; empty: unchanged.
    pub sort: String,
    /// `SORT_*`.
    pub sort_order: u32,
    /// Id of one of the fields to group by on that first show; empty: unchanged.
    pub group_by: String,
    /// `VIEW_*`; `VIEW_DEFAULT`: unchanged.
    pub view: u32,
    /// `PROFILE_*`.
    pub flags: u32,
    /// What filemar offers around the level: see [`Offers`].
    pub offers: Offers,
}

/// What filemar offers around a level whose children a profile shows; see
/// `filemar_plugin_api::abi::level`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Offers {
    /// Ids of filemar's commands offered in the level.
    pub commands: Vec<String>,
    /// filemar's commands that run the plugin's commands there.
    pub takeovers: Vec<Takeover>,
    /// Ids of the plugin's buttons, menu bar entries, background entries and status bar items shown there.
    pub buttons: Vec<String>,
    pub menu_bar_items: Vec<String>,
    pub background_items: Vec<String>,
    pub status_items: Vec<String>,
    /// Ids of the plugin's surfaces shown there: its views and panes.
    pub surfaces: Vec<String>,
}

/// One of filemar's commands run by one of the plugin's; see `filemar_plugin_api::abi::FmTakeover`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Takeover {
    /// filemar's command id.
    pub command: String,
    /// The plugin's own id of its command.
    pub run: String,
    /// Its title in the level; empty: filemar's.
    pub title: String,
}

/// How far a job is; see `filemar_plugin_api::abi::FmHostApi::job_progress`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct JobProgress {
    /// 0..=1; below 0: unknown.
    pub fraction: f64,
    pub done: u64,
    pub total: u64,
    /// What the job works on; may be empty.
    pub item: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part<'a>(node_type: &'a str, id: &'a str) -> NodeParts<'a> {
        NodeParts { id, node_type, ..NodeParts::default() }
    }

    fn list(ids: &[&str]) -> NodeList {
        let mut l = NodeList::default();
        for id in ids {
            l.push(part("row", id), [Value::Text(id), Value::Number(7)]);
        }
        l
    }

    #[test]
    fn an_item_of_a_path_list_keeps_its_texts_once() {
        let mut l = NodeList::default();
        let path = "/data/report.pdf";
        l.push(NodeParts { id: path, label: "report.pdf", real_is_id: true, ..NodeParts::default() }, []);
        assert_eq!((l.id(0), l.label(0), l.real_is_id(0), l.text.len()), (path, "report.pdf", true, path.len()));
        assert_eq!((l.values.len(), size_of::<NodeRec>()), (0, 28));
        let mut other = NodeList::default();
        other.push(part("row", "x"), []);
        other.append(l);
        assert_eq!(
            (other.label(1), other.real_is_id(1), other.node_type(1), other.node_type(0)),
            ("report.pdf", true, "", "row")
        );
    }

    #[test]
    fn values_and_types_come_back_after_appending() {
        let mut a = list(&["a", ""]);
        let mut b = NodeList::default();
        b.push(NodeParts { flags: IS_CONTAINER | 1, ..part("table", "b/c") }, [Value::None, Value::Number(-3)]);
        b.push(part("row", "d"), [Value::Text("x")]);
        a.append(b);
        assert_eq!((a.len(), a.id(1), a.label(2), a.types.len()), (4, "", "b/c", 2));
        assert_eq!((a.node_type(0), a.node_type(2), a.node_type(3)), ("row", "table", "row"));
        assert_eq!((a.value(0, 0), a.value(0, 1), a.value(0, 2)), (Value::Text("a"), Value::Number(7), Value::None));
        assert_eq!((a.value(2, 0), a.value(2, 1), a.value(3, 0)), (Value::None, Value::Number(-3), Value::Text("x")));
        assert_eq!((a.is_container(2), a.flags(2), a.is_container(3)), (true, 1, false));
        let encoded = postcard::to_allocvec(&a).unwrap();
        assert!(a.wire_size() >= encoded.len());
        assert_eq!(postcard::from_bytes::<NodeList>(&encoded).unwrap(), a);
    }

    #[test]
    fn nodes_that_follow_each_other_share_their_chain() {
        let mut l = list(&["top"]);
        for id in ["a", "b"] {
            l.push_deep(part("row", id), [], ["x", ""].into_iter());
        }
        l.push_deep(part("row", "c"), [], ["y"].into_iter());
        assert_eq!((l.chains.len(), l.has_chain(0), l.has_chain(2)), (2, false, true));
        assert_eq!(l.chain(2).collect::<Vec<_>>(), ["x", ""]);
        let mut all = list(&["first"]);
        all.push_deep(part("row", "z"), [], ["x", ""].into_iter());
        all.append(l);
        let chains: Vec<Vec<&str>> = (0..all.len()).map(|i| all.chain(i).collect()).collect();
        assert_eq!(chains, [vec![], vec!["x", ""], vec![], vec!["x", ""], vec!["x", ""], vec!["y"]]);
        all.push_from(&all.clone(), 5);
        assert_eq!((all.chain(6).collect::<Vec<_>>(), all.chains.len()), (vec!["y"], 3));
        all.replace_from(0, &all.clone(), 5);
        assert_eq!((all.id(0), all.len()), ("c", 7));
        let encoded = postcard::to_allocvec(&all).unwrap();
        assert!(all.wire_size() >= encoded.len());
    }
}
