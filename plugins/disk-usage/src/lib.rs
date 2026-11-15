//! filemar's Disk usage plugin, built on the general plugin API only: a view of the list area ("Disk usage" in the
//! View menu, the command palette and per tab) that draws the folder the tab shows as a squarified treemap of its
//! sizes, three levels deep ([`map`]). The folder is scanned once on threads of the plugin ([`scan`], [`state`]);
//! opening a subfolder (double click on its cell, or any navigation) shows it from the same tree, without reading
//! the disk again. "Rescan" in the header (or F5) scans again; a refresh of a list showing a scanned folder does too.

mod map;
mod os;
mod scan;
mod squarify;
mod state;
mod text;
mod tree;

use filemar_plugin_api::{
    CanvasSurface, Event, Events, FolderReason, Host, Plugin, PointerButton, Surface, SurfaceContent, SurfacePlace,
    SurfaceTargets,
};
use state::{SURFACE, Shared};
use std::path::Path;
use std::sync::Arc;

struct DiskUsage {
    shared: Arc<Shared>,
}

impl Plugin for DiskUsage {
    fn load(host: Host) -> Result<Self, String> {
        host.register_surface(&Surface {
            id: SURFACE,
            title: "Disk usage",
            icon: "",
            place: SurfacePlace::View,
            content: SurfaceContent::Canvas(CanvasSurface { hover: false }),
            targets: SurfaceTargets { folders: true, roots: false },
        })
        .map_err(|e| e.to_string())?;
        // Refreshes of scanned folders, and the texts in another language.
        host.subscribe(Events::FOLDER | Events::LANGUAGE).map_err(|e| e.to_string())?;
        Ok(DiskUsage { shared: Shared::new(host) })
    }

    fn event(&mut self, event: &Event<'_>) {
        let shared = &self.shared;
        match *event {
            Event::SurfaceShown { surface: SURFACE, window, folder } => shared.shown(window, folder),
            Event::SurfaceHidden { surface: SURFACE } => shared.hidden(),
            Event::CanvasSize { surface: SURFACE, window, width, height, .. } => shared.sized(window, width, height),
            Event::CanvasPointerDown { surface: SURFACE, window, button: PointerButton::Left, hit, .. } => match hit {
                map::RESCAN => shared.rescan(window),
                map::CANCEL => shared.cancel_scan(None),
                _ => {}
            },
            Event::CanvasKeyDown { surface: SURFACE, window, key, .. } => match key {
                "f5" => shared.rescan(window),
                "escape" => shared.cancel_scan(None),
                _ => {}
            },
            Event::JobCancelled { job } => shared.cancel_scan(Some(job)),
            Event::Folder { folder, reason: FolderReason::Refreshed, .. } => shared.refreshed(Path::new(folder)),
            Event::Language { .. } => shared.update_all(),
            _ => {}
        }
    }
}

impl Drop for DiskUsage {
    fn drop(&mut self) {
        self.shared.stop();
    }
}

filemar_plugin_api::export_plugin!(DiskUsage);
