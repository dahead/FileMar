//! Places of a plugin's own in the navigation pane: sections that show the children of a node.

use super::FmStr;

/// A section of the navigation pane that shows the children of a node (API 0.9,
/// [`super::FmHostApi::register_node_section`]): filemar asks the plugin for them ([`super::FmPluginApi::children`]
/// with [`super::PLACE_NAVIGATION`]) and shows each with its label and the icon of its type. A node with
/// [`super::NODE_HAS_CHILDREN`] expands into its own, asked for the same way, and so on: a hierarchy (server ▸
/// database ▸ table), a flat box of tools and the commits of a repository are the same to filemar.
/// [`super::FmHostApi::nodes_changed`] for a node updates what the pane shows below it. filemar holds a node whose
/// children the pane shows like one a list shows ([`super::FmHostApi::get_held_nodes`],
/// [`super::EVENT_NODE_RELEASED`]). A click shows a container in the list, a middle click in a new tab; the context
/// menu holds the plugin's entries for nodes ([`super::FmNodeMenuItem`]). The section shows while the node has
/// children; the user can collapse and hide it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNodeSection {
    pub size: usize,
    pub id: FmStr,
    /// The section's header, in filemar's language.
    pub title: FmStr,
    /// The node whose children the section shows: a root of the plugin, or a container below it.
    pub node: super::FmAddress,
}
