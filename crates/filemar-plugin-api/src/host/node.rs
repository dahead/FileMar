//! [`Host`]'s nodes (API 0.9, [`crate::abi::node`]): registering node types, fields, profiles and roots, naming
//! nodes, and telling filemar what changed.

use super::{Error, Host, check, string_sink};
use crate::abi::{FmAddress, FmStatus, FmStr, FmStrList};
use crate::{Address, Description, Field, NodeChanges, NodeType, Profile, Root};
use std::ffi::c_void;

impl Host {
    /// Registers a node type, replacing one of the same id. Callable from any thread at any time.
    pub fn register_node_type(&self, node_type: &NodeType<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the struct and its strings live for the call.
        check(node_type.with_abi(|raw| unsafe { (self.api.register_node_type)(self.api.host, raw) }))
    }

    /// Registers a field, replacing one of the same id. Callable from any thread at any time.
    pub fn register_field(&self, field: &Field<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the struct and its strings live for the call.
        check(unsafe { (self.api.register_field)(self.api.host, &field.to_abi()) })
    }

    /// Registers a profile – how the children of the containers naming it are shown –, replacing one of the same
    /// id. Its fields must be registered. Callable from any thread at any time.
    pub fn register_profile(&self, profile: &Profile<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the struct and what it points to live for the call.
        check(profile.with_abi(|raw| unsafe { (self.api.register_profile)(self.api.host, raw) }))
    }

    /// Registers a root; its node type and profile must be registered.
    pub fn register_root(&self, root: &Root<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the struct and its strings live for the call.
        check(unsafe { (self.api.register_root)(self.api.host, &root.to_abi()) })
    }

    /// The path that names the node `address` in every call that takes a path ([`Host::navigate`],
    /// [`Host::select`], [`Host::refresh`], [`Host::nodes_changed`], …). Never parse it: [`Host::node_address`]
    /// reads it.
    pub fn node_path(&self, address: &Address) -> Result<String, Error> {
        let mut out: Option<String> = None;
        // SAFETY: valid table; the address lives for the call; `out` is what `string_sink` writes to.
        let status = address
            .with_abi(|raw| unsafe { (self.api.node_path)(self.api.host, raw, (&raw mut out).cast(), string_sink) });
        check(status)?;
        out.ok_or(Error(FmStatus::FAILED))
    }

    /// The node that `path` names – as selections, invocations and events name nodes; `None` when it is no node
    /// of this plugin (e.g. a real file). Does not block.
    pub fn node_address(&self, path: &str) -> Option<Address> {
        let mut out: Option<Address> = None;
        // SAFETY: valid table; `out` outlives the call and is what `address_sink` writes to.
        let status =
            unsafe { (self.api.node_address)(self.api.host, FmStr::new(path), (&raw mut out).cast(), address_sink) };
        out.filter(|_| status == FmStatus::OK)
    }

    /// Children of the container `path` ([`Host::node_path`]) were added, changed or removed: lists showing them
    /// and children filemar holds change in place. Callable from any thread.
    pub fn nodes_changed(&self, path: &str, changes: &NodeChanges<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the changes and what they point to live for the call.
        check(changes.with_abi(|raw| unsafe { (self.api.nodes_changed)(self.api.host, FmStr::new(path), raw) }))
    }

    /// What the container `path` ([`Host::node_path`]) says about itself changed: lists showing its children,
    /// tabs and the address bar follow. Replaces the whole description. Callable from any thread.
    pub fn description_changed(&self, path: &str, description: &Description) -> Result<(), Error> {
        // SAFETY: valid table; the description and what it points to live for the call.
        check(
            description.with_abi(|raw| unsafe { (self.api.description_changed)(self.api.host, FmStr::new(path), raw) }),
        )
    }

    /// The paths of every container of the plugin whose children a list shows or filemar holds. Blocks until
    /// filemar answered.
    pub fn held_nodes(&self) -> Result<Vec<String>, Error> {
        let mut out: Vec<String> = Vec::new();
        // SAFETY: valid table; `out` outlives the call and is what `list_sink` writes to.
        check(unsafe { (self.api.get_held_nodes)(self.api.host, (&raw mut out).cast(), list_sink) })?;
        Ok(out)
    }
}

/// Copies the paths into `*user` (a `Vec<String>`).
unsafe extern "C" fn list_sink(user: *mut c_void, paths: FmStrList) {
    // SAFETY: `user` is the caller's `Vec<String>`; the list is borrowed for the call.
    unsafe {
        let out = &mut *user.cast::<Vec<String>>();
        out.extend(paths.as_slice().iter().map(|p| p.as_str().unwrap_or_default().to_owned()));
    }
}

/// Copies the address into `*user` (an `Option<Address>`).
unsafe extern "C" fn address_sink(user: *mut c_void, address: *const FmAddress) {
    // SAFETY: `user` is the caller's `Option<Address>`; the address is valid and borrowed for the call.
    unsafe {
        let Some(a) = crate::abi::read_struct(address) else { return };
        *user.cast::<Option<Address>>() = Address::from_abi(&a);
    }
}
