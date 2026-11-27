//! The folder colors and place icons of the shown folder's subfolders, and whether the folder lies in a cloud folder
//! with sync attributes (the Status column).

use super::FileList;
use crate::shared::Shared;
use filemar_core::folder_colors::Rgb;
use gpui::Context;
use std::collections::HashMap;

/// Folder colors of the shown folder's subfolders: the inherited color plus colors set on single subfolders; and
/// the subfolders that are places with their own icon (drives in This PC, Documents in the home folder).
#[derive(Default)]
pub(super) struct FolderColorMap {
    inherited: Option<Rgb>,
    items: HashMap<u32, Rgb>,
    /// [`filemar_core::folder_colors::FolderColors::version`] these colors were taken from.
    version: u64,
    places: HashMap<u32, filemar_platform::PlaceIcon>,
    /// The version of [`Shared::places`] the places were taken from.
    places_version: u64,
}

impl FolderColorMap {
    /// The color of `item`: its own, else the one the shown folder passes on.
    pub(super) fn color_of(&self, item: u32) -> Option<Rgb> {
        self.items.get(&item).copied().or(self.inherited)
    }
}

impl FileList {
    /// Whether a folder color or a place changed since the colors were taken.
    pub(super) fn colors_outdated(&self, cx: &Context<Self>) -> bool {
        let shared = Shared::get(cx);
        shared.settings.folder_colors.version() != self.colors.version
            || shared.places().1 != self.colors.places_version
    }

    pub(super) fn update_colors(&mut self, cx: &Context<Self>) {
        let shared = Shared::get(cx);
        let colors = &shared.settings.folder_colors;
        let (places, places_version) = shared.places();
        self.colors = FolderColorMap { version: colors.version(), places_version, ..FolderColorMap::default() };
        // Colors and place icons are those of the shown folder's subfolders: search hits come from anywhere below.
        if self.search.is_some() {
            return;
        }
        let here = places.children(&self.core.folder);
        if !here.is_empty() {
            let case = self.core.platform.path_case();
            for i in 0..self.core.listing.len() {
                let name = self.core.listing.os_name(i);
                if self.core.listing.item(i).is_dir()
                    && let Some((_, place)) = here.iter().find(|(n, _)| case.os_eq(n, name))
                {
                    self.colors.places.insert(i as u32, *place);
                }
            }
        }
        if colors.is_empty() {
            return;
        }
        self.colors.inherited = colors.inherited(&self.core.folder);
        let children = colors.children_of(&self.core.folder);
        if children.is_empty() {
            return;
        }
        let case = colors.case();
        for i in 0..self.core.listing.len() {
            if !self.core.listing.item(i).is_dir() {
                continue;
            }
            let key = case.key(self.core.listing.name(i));
            if let Some((_, color)) = children.iter().find(|(name, _)| *name == key) {
                self.colors.items.insert(i as u32, *color);
            }
        }
    }

    /// The place an item is (drive in This PC, Documents in the home folder), which picks its icon.
    pub(super) fn place(&self, item: u32) -> Option<filemar_platform::PlaceIcon> {
        self.colors.places.get(&item).copied()
    }

    pub(super) fn folder_color(&self, item: u32) -> Option<Rgb> {
        self.info().folder_color(item)
    }

    /// Whether the folder lies in a cloud folder with sync attributes (Cloud Files API): the status column is shown
    /// there (not in a Nextcloud folder on Linux, whose files carry no sync state).
    pub(super) fn is_cloud(&mut self) -> bool {
        // The monitor's cloud folders once it has looked (sync clients set up later included), else the ones read
        // at start.
        let net = self.net.snapshot();
        let version = if net.ready { net.cloud_version } else { 0 };
        if let Some((cloud, v)) = self.cloud
            && v == version
        {
            return cloud;
        }
        let Some(locations) = (if net.ready { Some(&net.cloud) } else { self.locations.get() }) else { return false };
        let case = self.core.platform.path_case();
        let cloud = locations.iter().any(|l| l.sync_state && case.is_under(&self.core.folder, &l.path));
        self.cloud = Some((cloud, version));
        cloud
    }
}
