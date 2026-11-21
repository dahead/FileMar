//! Sizes and durations of the timeline view (`list/timeline`). Colors come from the palette.

/// Card height a folder starts with, and the range Ctrl+wheel scales it in (beyond it only the lane scales, so
/// stacks open or close).
pub const CARD_HEIGHT: f32 = 168.0;
pub const CARD_MIN: f32 = 72.0;
pub const CARD_MAX: f32 = 320.0;
/// Card width as a share of its height.
pub const CARD_ASPECT: f32 = 0.82;
/// Space between two cards next to each other.
pub const CARD_GAP: f32 = 10.0;
pub const CARD_RADIUS: f32 = 8.0;
pub const CARD_PAD: f32 = 8.0;
/// Width of one time unit in cards when the unit is chosen.
pub const UNIT_CARDS: f32 = 3.0;
/// The finest scale: one minute per card.
pub const FINEST_SECONDS_PER_CARD: f64 = 60.0;
/// Space before the first and after the last card.
pub const LANE_PAD: f32 = 40.0;
/// The unit switch at the top left: height, padding of a segment, distance from the edges.
pub const SWITCH_HEIGHT: f32 = 28.0;
pub const SWITCH_PAD: f32 = 12.0;
pub const SWITCH_MARGIN: f32 = 10.0;
/// The time axis at the bottom: its height (line, ticks and two label rows) and its ticks.
pub const AXIS_HEIGHT: f32 = 52.0;
pub const TICK: f32 = 6.0;
/// Least space between two axis labels.
pub const LABEL_GAP: f32 = 14.0;
/// Least space between two ticks of the unit (closer ones are left out).
pub const TICK_MIN_SPACING: f32 = 4.0;
/// Zoom factor of one wheel notch or one Ctrl+Plus step, and the duration of its animation.
pub const ZOOM_STEP: f64 = 1.18;
pub const ZOOM_DURATION: f32 = 0.12;
/// Duration of moving to another scale (a new unit, zooming into a stack).
pub const FOCUS_DURATION: f32 = 0.28;
/// A stack zoomed into spreads over this share of the view.
pub const FOCUS_SHARE: f32 = 0.6;
/// Back cards of a stack drawn behind its front card, and their offset.
pub const STACK_LAYERS: usize = 2;
pub const STACK_OFFSET: f32 = 5.0;
/// A stack fanned out on hover: cards at most, their size as a share of a card, how much of a card the next one
/// covers, how high the arc rises, and the duration of fanning out.
pub const FAN_MAX: usize = 12;
pub const FAN_SCALE: f32 = 0.72;
pub const FAN_OVERLAP: f32 = 0.3;
pub const FAN_ARC: f32 = 18.0;
pub const FAN_DURATION: f32 = 0.15;
/// Pointer movement (pixels) after which a press drags instead of clicking.
pub const DRAG_THRESHOLD: f32 = 4.0;
/// The small badges (count of a stack, extension of a document): height and padding.
pub const BADGE_HEIGHT: f32 = 18.0;
pub const BADGE_PAD: f32 = 6.0;
/// Thumbnail sizes asked for (points): the smallest one at least as large as the card needs, so a smooth zoom
/// does not ask for a new picture on every frame.
pub const PICTURE_SIZES: [f32; 7] = [48.0, 64.0, 96.0, 128.0, 192.0, 256.0, 384.0];
/// Folders whose contents are read for their count and mosaic at most, and pictures per folder looked at.
pub const SCAN_FOLDERS: usize = 2000;
pub const SCAN_FILES: u32 = 24;
