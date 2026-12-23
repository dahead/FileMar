//! Which world a place lies in: how many levels it is below the home folder, outside of it below its drive or
//! server (`model::world` says which world that is).

use crate::model::World;
use filemar_fs::path::Place;
use filemar_view::explore::breadcrumbs::Breadcrumbs;
use filemar_view::view_host::ViewHost;
use gpui::App;

/// The world `place` lies in. While the home folder and the drives are not known yet, depth counts from the root.
pub(super) fn world_of(place: &Place, host: &dyn ViewHost, cx: &App) -> World {
    let chain = Breadcrumbs::chain(place);
    let case = host.path_case();
    let home = host.home(cx).map(Place::Folder);
    let is_home = |p: &Place| home.as_ref().is_some_and(|home| p.same(home, case));
    let is_drive = |p: &Place| {
        let drives = host.locations(cx).iter().filter(|l| l.kind.is_drive());
        p.local_folder().is_some_and(|folder| drives.into_iter().any(|l| l.path.same(folder, case)))
    };
    let start = chain
        .iter()
        .rposition(is_home)
        .or_else(|| chain.iter().rposition(is_drive))
        .or_else(|| chain.iter().position(|p| !p.is_virtual()));
    World::at_depth(start.map_or(0, |start| chain.len() - 1 - start))
}
