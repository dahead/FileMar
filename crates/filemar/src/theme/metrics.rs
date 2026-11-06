//! Every size, radius and duration of the UI in one place (Windows 11 / Fluent proportions, logical points).
//! Widgets read these constants instead of using numbers of their own.

// Tab and control metrics are used from phase 5/6 on (file list, tabs).
#![allow(dead_code)]

/// Title bar with the tabs (FileMan: 40).
pub const TITLE_BAR_HEIGHT: f32 = 40.0;
/// Width of one caption button (minimize, maximize, close) – Windows 11 uses 46.
pub const CAPTION_BUTTON_WIDTH: f32 = 46.0;
/// Free space left of the tabs: room to grab the window and to drop tabs (`filemar-ui` §3).
pub const TITLE_BAR_LEFT_GAP: f32 = 8.0;
/// Minimum free space between the last tab and the caption buttons.
pub const TITLE_BAR_RIGHT_GAP: f32 = 48.0;

pub const MENU_BAR_HEIGHT: f32 = 28.0;
pub const STATUS_BAR_HEIGHT: f32 = 26.0;
/// Text fields, buttons, combo boxes.
pub const CONTROL_HEIGHT: f32 = 32.0;
/// Menu entries.
pub const MENU_ITEM_HEIGHT: f32 = 28.0;
pub const MENU_MIN_WIDTH: f32 = 220.0;

/// Buttons, text fields, list highlights.
pub const RADIUS_CONTROL: u8 = 4;
/// Menus, tooltips, dialogs, palette.
pub const RADIUS_OVERLAY: u8 = 8;

/// Inner edge of the window where dragging resizes it (undecorated window).
pub const RESIZE_BORDER: f32 = 6.0;

pub const FONT_BODY: f32 = 14.0;
pub const FONT_SMALL: f32 = 12.0;
pub const FONT_HEADING: f32 = 20.0;
pub const FONT_MONO: f32 = 13.0;

/// Tooltip after hovering this long (seconds); neighbors open at once within the grace time.
pub const TOOLTIP_DELAY: f32 = 0.5;
pub const TOOLTIP_GRACE: f32 = 0.5;

// Durations of the functional animations (seconds, ease-out), `filemar-ui` §4.
/// Hover/press fades.
pub const MOTION_FAST: f32 = 0.083;
/// Small moves: tabs sliding aside, items gliding into place.
pub const MOTION_MOVE: f32 = 0.15;
/// Collapse/expand (tab groups).
pub const MOTION_COLLAPSE: f32 = 0.2;
