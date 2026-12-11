//! filemar's view framework: what every view of a tab's list builds on, with no knowledge of the app.
//!
//! - The list as the views read and change it ([`core`]: the items, the shown order, the selection, the viewport,
//!   the pointer), its geometry ([`layout`], [`scroll`]) and the items selected below the shown folder ([`deep`]).
//! - The view interface by role ([`view_roles`], [`view_mouse`]), one call's context with its requests and effects
//!   ([`view_cx`]), and the ports the app implements ([`view_host`]: settings, icons, tags; [`list_facts`]: what the
//!   list knows beside the core).
//! - What views share: the rows component ([`rows`]), item painting ([`paint`], [`marks`], [`icon`]), view parts
//!   ([`view_parts`]), the media views' tiles ([`media_tiles`]), scans ([`scan_job`], [`node_tags`], [`subfolder_counts`]), tables built from the items ([`built`]), what a
//!   command acts on ([`item_targets`]), the file classes' colors ([`class_color`]), a file's age ([`file_age`]),
//!   renames in a watcher's changes ([`item_fingerprint`]), the views' own commands ([`view_cmd`]), settings rows
//!   ([`settings_rows`]), worker messages ([`view_link`]), the drawn worlds' pixel art ([`art`]) and the kit of the
//!   views that walk through a folder ([`explore`]: keys, carried files, plates, breadcrumbs, panels, the canvas).
//! - The registered views ([`registry`]): each view's spec, and a list's states of them; the details view's columns
//!   by description ([`columns`]).

pub mod art;
pub mod built;
pub mod class_color;
pub mod columns;
pub mod core;
pub mod deep;
pub mod explore;
pub mod file_age;
pub mod icon;
pub mod item_fingerprint;
pub mod item_targets;
pub mod layout;
pub mod list_facts;
pub mod marks;
pub mod media_tiles;
pub mod node_tags;
pub mod paint;
pub mod pointer;
pub mod registry;
pub mod rows;
pub mod scan_job;
pub mod scroll;
pub mod settings_rows;
pub mod subfolder_counts;
pub mod view_cmd;
pub mod view_cx;
pub mod view_host;
pub mod view_link;
pub mod view_mouse;
pub mod view_parts;
pub mod view_prefs;
pub mod view_roles;
pub mod view_submenu;
