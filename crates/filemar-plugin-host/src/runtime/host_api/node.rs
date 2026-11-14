//! API 0.9: nodes – registering node types, fields, profiles and roots, naming nodes, changed children and
//! descriptions, the containers filemar holds.

use super::{HostContext, context, id, optional_id, read, status, text};
use crate::protocol::{Contribution, Field, FromHost, LogLevel, NodeType, Profile, Query, Reply, VIRTUAL_CACHE};
use crate::protocol::{NodeList, VirtualFolder};
use crate::runtime::nodes;
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{
    self, ALIGN_RIGHT, FmAddress, FmAddressSink, FmDescription, FmField, FmNode, FmNodeChanges, FmNodeType, FmProfile,
    FmRoot, FmStatus, FmStr, FmStrList, FmStrListSink, FmStrSink, PROFILE_FIELDS_MAX, SORT_DESCENDING,
    VIEW_LARGE_ICONS,
};
use std::ffi::c_void;

/// Whether `scheme` may start the addresses of a root: a lowercase ASCII letter, then letters, digits, `+`, `-`
/// and `.`; at most 32 bytes.
pub(super) fn valid_scheme(scheme: &str) -> bool {
    let b = scheme.as_bytes();
    (1..=32).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.'))
}

impl HostContext {
    /// Whether the plugin's node type `id` is a container; `None`: it has no such type.
    pub(in crate::runtime) fn container(&self, id: &str) -> Option<bool> {
        match self.registry().get(id) {
            Some(Contribution::NodeType(t)) => Some(t.flags & abi::NODE_TYPE_CONTAINER != 0),
            _ => None,
        }
    }

    /// Whether `id` is one of the plugin's roots.
    fn is_root(&self, id: &str) -> bool {
        matches!(self.registry().get(id), Some(Contribution::VirtualFolder(v)) if !v.scheme.is_empty())
    }

    /// Registers `contribution`, replacing one of the same kind and id (`same` says whether a registered one is
    /// of that kind); anything else under the id keeps it.
    pub(super) fn register_or_replace(
        &self,
        contribution: Contribution,
        same: fn(&Contribution) -> bool,
    ) -> Result<(), FmStatus> {
        let mut registry = self.registry();
        let translated = self.strings.translated(&contribution);
        match registry.get(contribution.id()) {
            Some(known) if same(known) => registry.replace(contribution),
            None if !registry.contains(contribution.id()) => registry.add(&[], contribution),
            _ => return Err(FmStatus::DUPLICATE_ID),
        }
        // Sent while holding the lock, so a racing `unregister` cannot overtake it.
        self.send(FromHost::Contribute { plugin: self.plugin, contribution: translated });
        Ok(())
    }
}

/// The root and chain of `address` when its root is one of `ctx`'s.
///
/// # Safety
/// `address` must be null or point to an address readable for the call, everything it points to as well.
pub(super) unsafe fn address(ctx: &HostContext, address: *const FmAddress) -> Result<(String, Vec<String>), FmStatus> {
    // SAFETY: forwarded.
    unsafe {
        let a = read(address)?;
        let root = id(a.root)?;
        if !ctx.is_root(root) {
            return Err(FmStatus::NOT_FOUND);
        }
        let chain = nodes::texts(a.chain, abi::CHAIN_MAX).map_err(|_| FmStatus::INVALID_ARGUMENT)?;
        Ok((root.to_owned(), chain))
    }
}

pub(super) unsafe extern "C" fn register_node_type(host: *mut c_void, node_type: *const FmNodeType) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, t) = (context(host), read(node_type)?);
            if t.flags & !abi::NODE_TYPE_ALL != 0 || t.capabilities & !abi::CAN_ALL != 0 || t.role > abi::ROLE_FOLDER {
                return Err(FmStatus::UNSUPPORTED);
            }
            // A file is no container, a folder is one.
            let container = t.flags & abi::NODE_TYPE_CONTAINER != 0;
            if (t.role == abi::ROLE_FILE && container) || (t.role == abi::ROLE_FOLDER && !container) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let icon = optional_id(t.icon)?;
            if !icon.is_empty() && !ctx.registry().is_icon(icon) {
                return Err(FmStatus::NOT_FOUND);
            }
            // One of filemar's icons, or one of the plugin's.
            let overlay = text(t.overlay)?;
            if overlay != abi::ICON_LINK && !(overlay.is_empty() || ctx.registry().is_icon(optional_id(t.overlay)?)) {
                return Err(FmStatus::NOT_FOUND);
            }
            let creates =
                nodes::texts(t.creates, abi::NODE_TYPE_CREATES_MAX).map_err(|_| FmStatus::INVALID_ARGUMENT)?;
            if !creates.iter().all(|id| crate::valid_id(id)) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let node_type = NodeType {
                creates,
                id: id(t.id)?.to_owned(),
                label: text(t.label)?.to_owned(),
                icon: icon.to_owned(),
                flags: t.flags,
                role: t.role,
                capabilities: t.capabilities,
                overlay: overlay.to_owned(),
            };
            ctx.register_or_replace(Contribution::NodeType(node_type), |c| matches!(c, Contribution::NodeType(_)))
        })()
    })
}

pub(super) unsafe extern "C" fn register_field(host: *mut c_void, field: *const FmField) -> FmStatus {
    // SAFETY: as `register_node_type`.
    status(unsafe {
        (|| {
            let (ctx, f) = (context(host), read(field)?);
            if f.kind > abi::FIELD_CREATED || f.align > ALIGN_RIGHT || f.flags & !abi::FIELD_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let field_id = id(f.id)?;
            if field_id == abi::SORT_BY_LABEL {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let field = Field {
                id: field_id.to_owned(),
                title: text(f.title)?.to_owned(),
                description: text(f.description)?.to_owned(),
                kind: f.kind,
                width: f.width,
                align: f.align,
                flags: f.flags,
            };
            ctx.register_or_replace(Contribution::Field(field), |c| matches!(c, Contribution::Field(_)))
        })()
    })
}

pub(super) unsafe extern "C" fn register_profile(host: *mut c_void, profile: *const FmProfile) -> FmStatus {
    // SAFETY: as `register_node_type`.
    status(unsafe {
        (|| {
            let (ctx, p) = (context(host), read(profile)?);
            if p.sort_order > SORT_DESCENDING || p.view > VIEW_LARGE_ICONS || p.flags & !abi::PROFILE_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let fields = nodes::texts(p.fields, PROFILE_FIELDS_MAX).map_err(|_| FmStatus::INVALID_ARGUMENT)?;
            let (sort, group_by) = (optional_id(p.sort)?, optional_id(p.group_by)?);
            let listed = |field: &str| fields.iter().any(|f| f == field);
            if !(sort.is_empty() || sort == abi::SORT_BY_LABEL || listed(sort))
                || !(group_by.is_empty() || listed(group_by))
            {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            {
                let registry = ctx.registry();
                if !fields.iter().all(|f| matches!(registry.get(f), Some(Contribution::Field(_)))) {
                    return Err(FmStatus::NOT_FOUND);
                }
            }
            let profile = Profile {
                id: id(p.id)?.to_owned(),
                fields,
                sort: sort.to_owned(),
                sort_order: p.sort_order,
                group_by: group_by.to_owned(),
                view: p.view,
                flags: p.flags,
                offers: super::level::offers(ctx, &p)?,
            };
            ctx.register_or_replace(Contribution::Profile(profile), |c| matches!(c, Contribution::Profile(_)))
        })()
    })
}

pub(super) unsafe extern "C" fn register_root(host: *mut c_void, root: *const FmRoot) -> FmStatus {
    // SAFETY: as `register_node_type`.
    status(unsafe {
        (|| {
            let (ctx, r) = (context(host), read(root)?);
            if r.flags & !abi::ROOT_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let (scheme, separator) = (text(r.scheme)?, text(r.separator)?);
            if !valid_scheme(scheme) || separator.is_empty() || separator.len() > 8 {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let (icon, node_type, profile) = (optional_id(r.icon)?, id(r.node_type)?, id(r.profile)?);
            if !icon.is_empty() && !ctx.registry().is_icon(icon) {
                return Err(FmStatus::NOT_FOUND);
            }
            if ctx.container(node_type) != Some(true) {
                return Err(if ctx.container(node_type).is_some() {
                    FmStatus::INVALID_ARGUMENT
                } else {
                    FmStatus::NOT_FOUND
                });
            }
            if !matches!(ctx.registry().get(profile), Some(Contribution::Profile(_))) {
                return Err(FmStatus::NOT_FOUND);
            }
            let root = VirtualFolder {
                id: id(r.id)?.to_owned(),
                title: text(r.title)?.to_owned(),
                icon: icon.to_owned(),
                flags: if r.flags & abi::ROOT_CACHE != 0 { VIRTUAL_CACHE } else { 0 },
                scheme: scheme.to_owned(),
                separator: separator.to_owned(),
                profile: profile.to_owned(),
                node_type: node_type.to_owned(),
                ..VirtualFolder::default()
            };
            ctx.contribute(&[], Contribution::VirtualFolder(root))
        })()
    })
}

pub(super) unsafe extern "C" fn node_path(
    host: *mut c_void,
    node: *const FmAddress,
    user: *mut c_void,
    sink: FmStrSink,
) -> FmStatus {
    // SAFETY: our pointer, an address valid for the call and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            let (root, chain) = address(ctx, node)?;
            let chain: Vec<&str> = chain.iter().map(String::as_str).collect();
            let path = filemar_core::chain::path(&ctx.id, &root, &chain);
            sink(user, FmStr::new(&path));
            Ok(())
        })()
    })
}

/// Whether `path` names a node of `ctx`'s roots.
fn own(ctx: &HostContext, path: &str) -> bool {
    virtual_folder::vfs_level(std::path::Path::new(path)).is_some_and(|p| p.plugin == ctx.id)
}

pub(super) unsafe extern "C" fn node_address(
    host: *mut c_void,
    path: FmStr,
    user: *mut c_void,
    sink: FmAddressSink,
) -> FmStatus {
    // SAFETY: our pointer, a borrowed string and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, path) = (context(host), text(path)?);
            let level = virtual_folder::vfs_level(std::path::Path::new(path)).filter(|p| p.plugin == ctx.id);
            let level = level.ok_or(FmStatus::NOT_FOUND)?;
            let chain: Vec<_> = filemar_core::chain::segments(level.argument).collect();
            let list: Vec<FmStr> = chain.iter().map(|s| FmStr::new(s)).collect();
            let address = FmAddress {
                size: size_of::<FmAddress>(),
                root: FmStr::new(level.folder),
                chain: FmStrList::new(&list),
            };
            sink(user, &address);
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn description_changed(
    host: *mut c_void,
    path: FmStr,
    description: *const FmDescription,
) -> FmStatus {
    // SAFETY: our pointer, a borrowed string and a description valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, path) = (context(host), text(path)?);
            if !own(ctx, path) {
                return Err(FmStatus::NOT_FOUND);
            }
            let description = nodes::copy_description(description).map_err(|e| {
                ctx.log(LogLevel::Error, format!("description_changed: {e}"));
                FmStatus::INVALID_ARGUMENT
            })?;
            ctx.send(FromHost::DescriptionChanged { plugin: ctx.plugin, path: path.to_owned(), description });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn nodes_changed(
    host: *mut c_void,
    path: FmStr,
    changes: *const FmNodeChanges,
) -> FmStatus {
    // SAFETY: our pointer and a string, nodes and lists valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, path, c) = (context(host), text(path)?, read(changes)?);
            if !own(ctx, path) {
                return Err(FmStatus::NOT_FOUND);
            }
            let copy = |ptr: *const FmNode, count| -> Result<NodeList, FmStatus> {
                nodes::copy_nodes(ptr, count, &|id| ctx.container(id)).map_err(|e| {
                    ctx.log(LogLevel::Error, format!("nodes_changed: {e}"));
                    FmStatus::INVALID_ARGUMENT
                })
            };
            let (added, changed) = (copy(c.added, c.added_count)?, copy(c.changed, c.changed_count)?);
            let removed = nodes::texts(c.removed, abi::NODES_MAX).map_err(|_| FmStatus::INVALID_ARGUMENT)?;
            ctx.send(FromHost::NodesChanged { plugin: ctx.plugin, path: path.to_owned(), added, changed, removed });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn get_held_nodes(host: *mut c_void, user: *mut c_void, sink: FmStrListSink) -> FmStatus {
    // SAFETY: our pointer and the plugin's sink (ABI contract).
    status(unsafe {
        (|| {
            let Reply::Paths(paths) = context(host).fetch(Query::HeldNodes)? else { return Err(FmStatus::FAILED) };
            let list: Vec<FmStr> = paths.iter().map(|p| FmStr::new(p)).collect();
            sink(user, FmStrList::new(&list));
            Ok(())
        })()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn schemes_are_lowercase_names() {
        assert!(super::valid_scheme("sftp") && super::valid_scheme("svn+ssh") && super::valid_scheme("a.b-1"));
        assert!(!super::valid_scheme("") && !super::valid_scheme("SFTP") && !super::valid_scheme("1x"));
        assert!(!super::valid_scheme("a:b") && !super::valid_scheme(&"a".repeat(33)));
    }
}
