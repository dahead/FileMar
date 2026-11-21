//! Sizes and durations of the timeline view (`list/timeline`). Colors come from the palette.

/// A file's card: width and height (picture, name and one line of detail), the space between two cards.
pub const ITEM_W: f32 = 104.0;
pub const ITEM_H: f32 = 124.0;
pub const SPACING: f32 = 12.0;
pub const CARD_RADIUS: f32 = 8.0;
pub const CARD_PAD: f32 = 7.0;
/// Most files one column holds across the axis (fewer when the view has less room).
pub const MAX_LANES: u32 = 8;
/// Columns a full moment spreads over beyond its first before the rest is counted as "+N".
pub const SPREAD: u32 = 3;
/// A cluster: room along the axis in columns (least, most), and lanes across it.
pub const CLUSTER_COLUMNS: f32 = 2.0;
pub const CLUSTER_MAX_COLUMNS: f32 = 3.0;
pub const CLUSTER_LANES: u32 = 2;
/// Pictures a cluster shows at most, and the height of its type bar.
pub const CLUSTER_PICTURES: usize = 4;
pub const TYPE_BAR: f32 = 6.0;
/// Clusters of an hour or a minute with at least this many items are a batch (one copy, one export).
pub const BATCH_ITEMS: u32 = 50;
/// The widest stretch of empty time (a gap marker), and the room after the undated bucket.
pub const GAP: f32 = 28.0;
pub const UNDATED_GAP: f32 = 44.0;
/// Room before the first and after the last block.
pub const PAD: f32 = 28.0;
/// The time axis: height of one row (horizontal), width of the axis (vertical, newest on top), room between a
/// label and its tick.
pub const AXIS_ROW: f32 = 19.0;
pub const AXIS_WIDTH: f32 = 172.0;
pub const LABEL_PAD: f32 = 4.0;
/// Least space between two labels of a row, and least average spacing of a row's units for the row to show.
pub const LABEL_GAP: f32 = 12.0;
pub const ROW_SPACING_H: f32 = 34.0;
pub const ROW_SPACING_V: f32 = 22.0;
/// Boundaries of one row looked at per frame at most.
pub const MAX_TICKS: usize = 1500;
/// The overview strip: its thickness, and the width of one bar of its histogram.
pub const OVERVIEW: f32 = 40.0;
pub const OVERVIEW_BIN: f32 = 3.0;
/// Grip width at the ends of the overview's window (dragging there resizes it).
pub const OVERVIEW_GRIP: f32 = 6.0;
/// Corner radius of the strip and its window.
pub const OVERVIEW_RADIUS: f32 = 4.0;
/// The finest zoom lets this many columns of the finest slot side by side in a minute (pixels per second follow
/// from the column pitch).
pub const FINEST_COLUMNS_PER_MINUTE: f32 = 8.0;
/// Coarsest zoom considered at all (pixels per second): a century fits into a few hundred pixels.
pub const COARSEST: f64 = 1e-8;
/// Zoom factor of one wheel notch or one key press, and the duration of its animation.
pub const ZOOM_STEP: f64 = 1.25;
pub const ZOOM_DURATION: f32 = 0.16;
/// Duration of a jump (zoom to fit, go to date, Home / End / T, overview click).
pub const JUMP_DURATION: f32 = 0.26;
/// A cluster zoomed into fills this share of the view.
pub const FIT_SHARE: f32 = 0.85;
/// Duration of a regrouping (clusters splitting and merging, columns parting).
pub const REGROUP_DURATION: f32 = 0.2;
/// Smooth wheel scrolling: duration to reach the target; pixels a notch moves (in columns).
pub const SCROLL_DURATION: f32 = 0.14;
pub const NOTCH_COLUMNS: f32 = 1.0;
/// Inertia after a drag: the velocity's half-life (seconds) and the speed below which it stops (pixels / s).
pub const FLING_HALF_LIFE: f32 = 0.12;
pub const FLING_STOP: f32 = 20.0;
/// PageUp / PageDown pan by this share of the view.
pub const PAGE_SHARE: f32 = 0.85;
/// Pointer movement (pixels) after which a press drags instead of clicking.
pub const DRAG_THRESHOLD: f32 = 4.0;
/// Edge scrolling while a band is dragged: the edge's width and the speed (pixels per second).
pub const EDGE: f32 = 24.0;
pub const EDGE_SPEED: f32 = 900.0;
/// Hover: the tooltip after this delay, a picture's larger preview after this one; the preview's size.
pub const TIP_DELAY: f32 = 0.5;
pub const PREVIEW_DELAY: f32 = 1.0;
pub const PREVIEW: f32 = 240.0;
pub const TIP_WIDTH: f32 = 300.0;
/// Inner padding of the tooltip, and its distance from the pointer.
pub const TIP_PAD: f32 = 8.0;
pub const TIP_OFFSET: f32 = 16.0;
/// Where the timeline was left is remembered this long after the last change.
pub const SPOT_SAVE_DELAY: f32 = 1.5;
/// Positions kept in the timeline's back history.
pub const HISTORY: usize = 50;
/// The go to date field: width and height.
pub const GOTO_W: f32 = 260.0;
pub const GOTO_H: f32 = 28.0;
/// The small badges (extension of a document): height and padding.
pub const BADGE_HEIGHT: f32 = 18.0;
pub const BADGE_PAD: f32 = 6.0;
/// Thumbnail sizes asked for (points): the smallest one at least as large as the card needs.
pub const PICTURE_SIZES: [f32; 7] = [48.0, 64.0, 96.0, 128.0, 192.0, 256.0, 384.0];
/// Folders whose contents are read for their count and mosaic at most, and pictures per folder looked at.
pub const SCAN_FOLDERS: usize = 2000;
pub const SCAN_FILES: u32 = 24;
