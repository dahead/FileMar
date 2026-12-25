//! The [`thumbnails`] of files, on the papers on the desk and in the computer's lists. What a file is like has to be known
//! for that; a worker reads it.

use crate::print::Picture;
use filemar_fs::listing::stat_std;
use filemar_fs::path::LocalPath;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::{Icon, IconGeneration, LocalItem, ThumbStamp, ViewHost, with_icons};
use gpui::{App, Context, EntityId, Global};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// What is known of a file.
#[derive(Clone, Copy, Debug)]
enum Known {
    /// A worker looks for the first time.
    Asked,
    /// `None`: it gets no thumbnail.
    Seen { stamp: Option<ThumbStamp>, since: Instant },
    /// A worker looks again.
    Again { stamp: Option<ThumbStamp> },
}

impl Known {
    fn stamp(self) -> Option<ThumbStamp> {
        match self {
            Known::Asked => None,
            Known::Seen { stamp, .. } | Known::Again { stamp } => stamp,
        }
    }

    /// While a worker looks, if it is to look at all.
    fn asked_again(self) -> Option<Known> {
        /// So long a look counts.
        const LASTS: Duration = Duration::from_secs(20);
        match self {
            Known::Seen { stamp, since } if since.elapsed() > LASTS => Some(Known::Again { stamp }),
            Known::Asked | Known::Seen { .. } | Known::Again { .. } => None,
        }
    }
}

/// The files that were asked for, for all windows.
#[derive(Default)]
struct Files(HashMap<LocalPath, Known>);

impl Global for Files {}

/// What the thumbnails of `files` are made from, as far as it is known. The others are looked at.
fn stamps(files: &[&LocalPath], cx: &mut App) -> Vec<Option<ThumbStamp>> {
    let known = &mut cx.default_global::<Files>().0;
    let mut unknown = Vec::new();
    for &path in files {
        let asked = known.get(path).map_or(Some(Known::Asked), |known| known.asked_again());
        if let Some(asked) = asked {
            known.insert(path.clone(), asked);
            unknown.push(path.clone());
        }
    }
    let stamps = files.iter().map(|&path| known.get(path).and_then(|known| known.stamp())).collect();
    if !unknown.is_empty() {
        let look = move || {
            let stamp =
                |path: &LocalPath| stat_std(path.as_path()).and_then(|meta| ThumbStamp::for_thumbnail_of(&meta));
            unknown.into_iter().map(|path| (stamp(&path), path)).collect::<Vec<_>>()
        };
        filemar_ui_base::worker::run_app(cx, "office-thumbnails", look, |seen, cx| {
            let known = &mut cx.global_mut::<Files>().0;
            let since = Instant::now();
            let mut is_news = false;
            for (stamp, path) in seen.into_iter().flatten() {
                let before = known.insert(path, Known::Seen { stamp, since });
                is_news |= before.and_then(Known::stamp) != stamp;
            }
            if is_news {
                cx.refresh_windows();
            }
        });
    }
    stamps
}

/// Who shows thumbnails: it is drawn again when those it missed arrive.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Viewer {
    /// The list or entity.
    pub(crate) entity: EntityId,
    /// What its requests to the icon cache belong to.
    pub(crate) generation: IconGeneration,
}

impl Viewer {
    /// One for the entity of `cx`, for as long as it lives.
    pub(crate) fn of_entity<T: 'static>(host: &'static dyn ViewHost, cx: &mut Context<T>) -> Option<Viewer> {
        let entity = cx.entity_id();
        let generation = with_icons(host, cx, |icons, _| Some(icons.new_folder(None)))?;
        cx.on_release(move |_, cx| with_icons(host, cx, |icons, _| icons.release(generation))).detach();
        Some(Viewer { entity, generation })
    }
}

/// The size pictures in the room are asked for in: about as large as they are seen from nearby.
pub(crate) const ROOM_PIXELS: u32 = 512;

/// The thumbnails of what is in the room, by what each belongs to, those that are there; the view is painted again when
/// others arrive.
pub(crate) fn pictures<K: Clone>(files: &[(K, LocalPath)], vcx: &mut ViewMut<'_>, cx: &mut App) -> Vec<(K, Picture)> {
    let host = vcx.host();
    let generation = with_icons(host, cx, |icons, _| Some(vcx.core.icon_generation(icons)));
    let Some(generation) = generation else { return Vec::new() };
    let viewer = Viewer { entity: vcx.core.list_id(), generation };
    let paths: Vec<&LocalPath> = files.iter().map(|(_, path)| path).collect();
    let icons = thumbnails(&paths, ROOM_PIXELS, viewer, host, cx);
    let picture = |((key, _), icon): (&(K, LocalPath), Option<Icon>)| Some((key.clone(), Picture::of(&icon?)?));
    files.iter().zip(icons).filter_map(picture).collect()
}

/// The thumbnail of each of `files` in a size of about `pixels`, as far as they are there.
pub(crate) fn thumbnails(
    files: &[&LocalPath],
    pixels: u32,
    viewer: Viewer,
    host: &'static dyn ViewHost,
    cx: &mut App,
) -> Vec<Option<Icon>> {
    let stamps = stamps(files, cx);
    with_icons(host, cx, |icons, _| {
        let thumbnail = |(path, stamp): (&&LocalPath, Option<ThumbStamp>)| {
            icons.thumbnail(LocalItem::At(path), stamp?, pixels, viewer.generation).into_icon()
        };
        let found = files.iter().zip(stamps).map(thumbnail).collect();
        if icons.take_missed() {
            icons.wait(viewer.entity);
        }
        found
    })
}
