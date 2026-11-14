use super::*;
use filemar_plugin_api::abi::{SURFACE_NAVIGATION_PANE, SURFACE_TARGETS_ALL, SURFACE_VIEW};
use filemar_plugin_host::client::{Offers, Profile, VirtualFolder};

const PLUGIN: &str = "surfaces-test";

fn surface(id: &str, place: u32, targets: u32) -> Surface {
    Surface {
        id: id.into(),
        title: id.into(),
        icon: String::new(),
        place,
        targets,
        content: SurfaceContent::Widgets(Vec::new()),
    }
}

fn ids(defs: &[Arc<Def>]) -> Vec<&str> {
    defs.iter().map(|d| d.key.id.as_str()).collect()
}

#[test]
fn folders_get_the_surfaces_for_folders_and_a_level_those_its_profile_names() {
    set(PLUGIN, surface("folders", SURFACE_VIEW, SURFACE_FOLDERS));
    set(PLUGIN, surface("both", SURFACE_VIEW, SURFACE_TARGETS_ALL));
    set(PLUGIN, surface("roots", SURFACE_VIEW, SURFACE_ROOTS));
    set(PLUGIN, surface("pane", SURFACE_NAVIGATION_PANE, SURFACE_TARGETS_ALL));
    let real = Path::new("/tmp");
    let view_ids =
        |folder: &Path| ids(&for_list(SURFACE_VIEW, folder)).iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mine = |v: Vec<String>| {
        v.into_iter().filter(|id| ["folders", "both", "roots"].contains(&id.as_str())).collect::<Vec<_>>()
    };
    assert_eq!(mine(view_ids(real)), ["folders", "both"]);
    assert_eq!(ids(&for_list(SURFACE_NAVIGATION_PANE, real)).iter().filter(|id| **id == "pane").count(), 1);

    let offers = |surfaces: &[&str], commands: &[&str]| Offers {
        surfaces: surfaces.iter().map(|s| (*s).to_owned()).collect(),
        commands: commands.iter().map(|s| (*s).to_owned()).collect(),
        ..Offers::default()
    };
    // The profile's order; a surface only for folders is not shown in a level even when named.
    let profile = Profile { id: "p".into(), offers: offers(&["roots", "folders", "both"], &[]), ..Profile::default() };
    crate::plugins::vfs::profiles::set(PLUGIN, profile);
    let root = VirtualFolder {
        id: "r".into(),
        scheme: "surfaces-test".into(),
        separator: "/".into(),
        profile: "p".into(),
        ..VirtualFolder::default()
    };
    crate::plugins::virtual_folders::add(PLUGIN, root).unwrap();
    let level = filemar_core::chain::path::<&str>(PLUGIN, "r", &[]);
    let level = Path::new(&level);
    assert_eq!(view_ids(level), ["roots", "both"]);
    assert!(for_list(SURFACE_NAVIGATION_PANE, level).is_empty(), "the profile does not name the pane");
    assert!(!builtin_views(level), "the profile names no view of filemar's");
    let with_details = Profile { id: "p".into(), offers: offers(&[], &["View(Details)"]), ..Profile::default() };
    crate::plugins::vfs::profiles::set(PLUGIN, with_details);
    assert!(builtin_views(level) && builtin_views(real));

    // Registered again: replaced in place; removed: gone.
    set(PLUGIN, surface("folders", SURFACE_VIEW, SURFACE_ROOTS));
    assert_eq!(mine(view_ids(real)), ["both"]);
    remove(PLUGIN, Some(&["both".to_owned()]));
    assert!(mine(view_ids(real)).is_empty());
    remove(PLUGIN, None);
    assert!(get(&Key { plugin: PLUGIN.into(), id: "pane".into() }).is_none());
    crate::plugins::virtual_folders::remove(PLUGIN, None);
    crate::plugins::vfs::profiles::remove(PLUGIN, None);
}
