//! What the process found at the start, some of it read in the background: the sidebar locations, the installed
//! shells, the OS UI language, the config folder, and the places built from the locations and the network.

use crate::network::{NetSnapshot, NetworkMonitor};
use crate::places::{Places, SharedPlaces};
use filemar_core::launch::CustomShell;
use filemar_core::launch::ShellInfo;
use filemar_core::store::ConfigDir;
use filemar_fs::path::MountPoints;
use filemar_i18n::Language;
use filemar_platform::{Location, LocationGroup, Platform};
use gpui::{App, Global};
use std::cell::RefCell;
use std::sync::{Arc, OnceLock};

pub(crate) struct Discovery {
    /// Sidebar locations (user folders, cloud, drives), read once in the background.
    locations: Arc<OnceLock<Vec<Location>>>,
    /// Installed shells (default first), detected once in the background.
    shells: Arc<OnceLock<Vec<ShellInfo>>>,
    /// The OS UI language, used while the language setting follows the system.
    system_language: Language,
    /// Folder of the settings and session files.
    config_dir: ConfigDir,
    /// Which paths are places with their own icon ([`Self::places_for`]).
    places: RefCell<PlacesCache>,
}

/// [`Places`] and what they were built from: whether the locations were read, the network snapshot.
#[derive(Default)]
struct PlacesCache {
    built: Option<PlacesSource>,
    shared: SharedPlaces,
}

/// What the places were built from.
#[derive(Clone, Copy, PartialEq, Eq)]
struct PlacesSource {
    /// The locations were read.
    locations_read: bool,
    /// The network monitor's check.
    network: u64,
}

impl Global for Discovery {}

impl Discovery {
    /// Starts reading the locations and the shells in the background.
    pub(crate) fn start(platform: &'static dyn Platform, config_dir: ConfigDir) -> Self {
        let locations = Arc::new(OnceLock::new());
        let cell = locations.clone();
        filemar_ui_base::worker::detach("locations", move || {
            let _ = cell.set(platform.places().locations());
        });
        let shells = Arc::new(OnceLock::new());
        let cell = shells.clone();
        filemar_ui_base::worker::detach("shells", move || {
            let _ = cell.set(platform.shells().shells());
        });
        let system_language =
            platform.system().ui_language().map(|locale| Language::from_code(locale.as_str())).unwrap_or_default();
        Self { locations, shells, system_language, config_dir, places: RefCell::default() }
    }

    pub(crate) fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// The sidebar locations (empty while they are still being read in the background).
    pub(crate) fn locations(&self) -> &Arc<OnceLock<Vec<Location>>> {
        &self.locations
    }

    /// The OS UI language.
    pub(crate) fn system_language(&self) -> Language {
        self.system_language
    }

    /// Folder of the settings and session files.
    pub(crate) fn config_dir(&self) -> &ConfigDir {
        &self.config_dir
    }

    /// The shells to choose from: the installed ones (default first) and the user's own (`custom`, from the
    /// settings); `None` while the installed ones are still being looked for.
    pub(crate) fn shell_list(&self, custom: &[CustomShell]) -> Option<Vec<ShellInfo>> {
        let detected = self.shells.get()?;
        Some(filemar_core::launch::with_custom_shells(detected, custom))
    }

    /// Which paths are places with their own icon for the network monitor's check `net`, and a version that changes
    /// only when they do (views compare it to mark their items again). Built again when the locations were read or
    /// the network monitor looked again.
    pub(crate) fn places_for(&self, net: &NetSnapshot) -> SharedPlaces {
        let locations = self.locations.get();
        let key = PlacesSource { locations_read: locations.is_some(), network: net.version };
        let mut cache = self.places.borrow_mut();
        if cache.built != Some(key) {
            cache.built = Some(key);
            let case = filemar_platform::current().path_case();
            let places = Places::build(locations.map_or(&[][..], Vec::as_slice), net, case);
            if places != *cache.shared.places {
                cache.shared = SharedPlaces { places: Arc::new(places), version: cache.shared.version.next() };
            }
        }
        cache.shared.clone()
    }
}

/// The mount points as they are now, read when a drag or an operation starts: a stick mounted a minute ago is a
/// volume of its own (a drop there copies), one that is gone is none any more. The drives come from the network
/// monitor, which follows mounts; the locations read at the start only add what it does not list.
pub(crate) fn current_mounts(cx: &App) -> Arc<MountPoints> {
    let net = NetworkMonitor::get(cx).snapshot();
    let at_start =
        if net.ready { &[][..] } else { Discovery::get(cx).locations.get().map(Vec::as_slice).unwrap_or_default() };
    let volumes = net.drives.iter().chain(&net.locations).chain(at_start);
    let points =
        volumes.filter(|l| matches!(l.group, LocationGroup::Drives | LocationGroup::Network)).map(|l| l.path.clone());
    Arc::new(MountPoints::new(points, filemar_platform::current().path_case()))
}
