//! Every size, radius and duration of the UI in one place (Windows 11 / Fluent proportions, logical points).
//! Widgets read these constants instead of using numbers of their own.

/// Title bar with the tabs.
pub(crate) const TITLE_BAR_HEIGHT: f32 = 40.0;
/// Width of one caption button (minimize, maximize, close) – Windows 11 uses 46.
pub(crate) const CAPTION_BUTTON_WIDTH: f32 = 46.0;
/// Free space left of the tabs: room to grab the window and to drop tabs (`filemar-ui` §3).
pub(crate) const TITLE_BAR_LEFT_GAP: f32 = 40.0;
/// Minimum free space between the last tab and the caption buttons.
pub(crate) const TITLE_BAR_RIGHT_GAP: f32 = 48.0;

pub(crate) const MENU_BAR_HEIGHT: f32 = 28.0;
pub(crate) const STATUS_BAR_HEIGHT: f32 = 26.0;
/// Text fields, buttons, combo boxes.
pub(crate) const CONTROL_HEIGHT: f32 = 32.0;
/// Space above and below the lines of a multi-line text field.
pub(crate) const TEXT_AREA_PADDING: f32 = 6.0;
/// Menu entries.
pub(crate) const MENU_ITEM_HEIGHT: f32 = 28.0;
/// How far an indented menu entry (below a header) starts in.
pub(crate) const MENU_INDENT: f32 = 16.0;
pub(crate) const MENU_MIN_WIDTH: f32 = 220.0;

/// Buttons, text fields, list highlights.
pub(crate) const RADIUS_CONTROL: u8 = 4;
/// Menus, tooltips, dialogs, palette.
pub(crate) const RADIUS_OVERLAY: u8 = 8;

/// Inner edge of the window where dragging resizes it (undecorated window).
pub(crate) const RESIZE_BORDER: f32 = 6.0;

pub(crate) const FONT_BODY: f32 = 14.0;
pub(crate) const FONT_SMALL: f32 = 12.0;
/// Bold names on maps (the metro map's stations) and the name of a map's top.
pub(crate) const FONT_MAP: f32 = 15.0;
pub(crate) const FONT_MAP_TITLE: f32 = 19.0;
pub(crate) const FONT_HEADING: f32 = 20.0;
pub(crate) const FONT_MONO: f32 = 13.0;

/// A submenu opens (or closes for another entry) once the pointer rests this long (seconds, Windows' default), so a
/// diagonal move towards a submenu's entries does not close it.
pub(crate) const MENU_HOVER_DELAY: f32 = 0.4;
/// Holding the back or forward button this long (seconds) opens its history menu, like the browsers.
pub(crate) const LONG_PRESS: f32 = 0.5;

// Durations of the functional animations (seconds, ease-out), `filemar-ui` §4.
/// Hover/press fades.
pub(crate) const MOTION_FAST: f32 = 0.083;
/// Small moves: tabs sliding aside, items gliding into place.
pub(crate) const MOTION_MOVE: f32 = 0.15;
/// Collapse/expand (tab groups).
pub(crate) const MOTION_COLLAPSE: f32 = 0.2;
/// One turn of a spinner (search, preview loading).
pub(crate) const SPINNER_PERIOD: f32 = 0.9;
/// One pass of the busy bar's segment (work of unknown length).
pub(crate) const BUSY_PERIOD: f32 = 1.2;
/// Frame interval of animations on software rendering without a GPU (20 frames/s).
pub(crate) const LOW_FRAME_RATE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);

// ---- File list (phase 5)
/// Row of the details view (Windows 11 Explorer: 28–32).
pub(crate) const LIST_ROW_HEIGHT: f32 = 28.0;
pub(crate) const LIST_HEADER_HEIGHT: f32 = 30.0;
/// Half the width of the sort chevron at a header cell's right edge, and the gap between it and the label.
pub(crate) const SORT_ARROW_HALF: f32 = 4.0;
pub(crate) const SORT_ARROW_GAP: f32 = 4.0;
/// Small icons (details, list).
pub(crate) const ICON_SMALL: f32 = 16.0;
/// Horizontal padding inside a cell.
pub(crate) const CELL_PAD: f32 = 8.0;
/// Space between icon and name.
pub(crate) const ICON_GAP: f32 = 8.0;
/// Diameter of a tag's color dot, the step between overlapping dots, and the gap between a name and its dots.
pub(crate) const TAG_DOT: f32 = 9.0;
pub(crate) const TAG_DOT_STEP: f32 = 5.0;
pub(crate) const TAG_GAP: f32 = 6.0;
/// Narrowest a details column can get by resizing.
pub(crate) const COLUMN_MIN_WIDTH: f32 = 40.0;
/// Pointer distance from a column border that grabs it for resizing.
pub(crate) const COLUMN_GRIP: f32 = 4.0;
/// Column width and row height of the list view.
pub(crate) const LIST_COLUMN_WIDTH: f32 = 260.0;
pub(crate) const LIST_ITEM_HEIGHT: f32 = 26.0;
/// Zoomed details/list rows: icon + this much height (tiles: twice as much).
pub(crate) const ZOOM_ROW_PAD: f32 = 12.0;
/// Tiles: cell size and icon.
pub(crate) const TILE_WIDTH: f32 = 280.0;
pub(crate) const TILE_HEIGHT: f32 = 68.0;
pub(crate) const TILE_ICON: f32 = 48.0;
/// Icon views: cell = icon + this much width, icon + text lines below.
pub(crate) const ICON_CELL_EXTRA_WIDTH: f32 = 44.0;
pub(crate) const ICON_CELL_TEXT_HEIGHT: f32 = 42.0;
/// Gap between cells of the grid views.
pub(crate) const GRID_GAP: f32 = 4.0;
/// Inner margin around the items of every view.
pub(crate) const LIST_MARGIN: f32 = 4.0;
/// Rubber band near the list edge: scroll speed in points per second at the edge.
pub(crate) const AUTOSCROLL_SPEED: f32 = 900.0;
/// Type-ahead: typing after this pause (seconds) starts a new search.
pub(crate) const TYPE_AHEAD_RESET: f64 = 1.0;
/// Hidden items are drawn with this opacity.
pub(crate) const HIDDEN_OPACITY: f32 = 0.6;

// ---- Tabs, navigation, sidebar (phase 6)
/// Distance from the top of the title bar to the top of a tab.
pub(crate) const TAB_TOP_GAP: f32 = 6.0;
pub(crate) const TAB_MAX_WIDTH: f32 = 240.0;
/// Narrowest tab: icon (and the close button of the active tab).
pub(crate) const TAB_MIN_WIDTH: f32 = 100.0;
/// Below this width only the active tab shows its close button.
pub(crate) const TAB_CLOSE_MIN_WIDTH: f32 = 96.0;
pub(crate) const TAB_RADIUS: u8 = 8;
/// Opacity of the group color behind an inactive member tab.
pub(crate) const TAB_GROUP_TINT: f32 = 0.10;
/// Opacity of the folder color behind an inactive tab outside groups.
pub(crate) const TAB_FOLDER_TINT: f32 = 0.16;
pub(crate) const TAB_PAD: f32 = 10.0;
/// Width of a pinned tab (icon only).
pub(crate) const TAB_PINNED_WIDTH: f32 = 2.0 * TAB_PAD + ICON_SMALL;
pub(crate) const TAB_CLOSE_SIZE: f32 = 20.0;
/// The handle before the halves of a split view in the tab bar (its icon; dragging it moves the pair).
pub(crate) const PAIR_HANDLE_WIDTH: f32 = 26.0;
pub(crate) const NEW_TAB_BUTTON: f32 = 28.0;
pub(crate) const GROUP_CHIP_HEIGHT: f32 = 22.0;
pub(crate) const GROUP_CHIP_PAD: f32 = 9.0;
/// Chip of an unnamed group (a colored dot).
pub(crate) const GROUP_CHIP_DOT: f32 = 22.0;
pub(crate) const GROUP_LINE: f32 = 3.0;
/// Space between a group chip and its neighbors.
pub(crate) const GROUP_CHIP_MARGIN: f32 = 4.0;
/// Dragging a tab this far above or below the tab bar detaches it (new window or another window).
pub(crate) const TAB_DETACH_DISTANCE: f32 = 40.0;
/// Navigation bar below the title bar (back, forward, up, address).
pub(crate) const NAV_BAR_HEIGHT: f32 = 44.0;
pub(crate) const NAV_BUTTON: f32 = 32.0;
/// Command bar below the address row: height, button size, inner padding, drop-down arrow.
/// Resize grip at the right end of the status bar.
pub(crate) const RESIZE_GRIP: f32 = 16.0;
pub(crate) const COMMAND_BAR_HEIGHT: f32 = 38.0;
pub(crate) const TOOL_BUTTON: f32 = 32.0;
pub(crate) const TOOL_PADDING: f32 = 8.0;
pub(crate) const TOOL_CHEVRON: f32 = 14.0;
/// Below this window width the command bar drops the labels of New, Sort and View.
pub(crate) const COMMAND_BAR_COMPACT: f32 = 720.0;
/// Breadcrumb chevron button (opens the subfolder picker).
pub(crate) const CRUMB_CHEVRON: f32 = 20.0;
pub(crate) const PICKER_MAX_HEIGHT: f32 = 420.0;
pub(crate) const SIDEBAR_WIDTH: f32 = 220.0;
pub(crate) const SIDEBAR_MIN_WIDTH: f32 = 140.0;
pub(crate) const SIDEBAR_ROW_HEIGHT: f32 = 28.0;
pub(crate) const SIDEBAR_INDENT: f32 = 16.0;

// ---- File operations (phase 7)
/// Width of a card at the bottom of the file list (file operations, small jobs); narrow windows shrink it.
pub(crate) const OPS_CARD_WIDTH: f32 = 560.0;
/// A card's icon column (16 px icon and gap): the lines below its header start here.
pub(crate) const OPS_CARD_INDENT: f32 = 26.0;
/// Height of a card's compact buttons and icon buttons.
pub(crate) const OPS_CARD_BUTTON: f32 = 28.0;
/// Side padding of the jobs view (its bar and list).
pub(crate) const JOBS_PAD: f32 = 16.0;
/// From this many cards on, one summary card stands for them and the single cards fold out above it.
pub(crate) const OPS_STACK_FROM: usize = 3;
/// The folded-out single cards scroll beyond this share of the window's height.
pub(crate) const OPS_STACK_MAX_SHARE: f32 = 0.5;
/// A finished card without errors goes away this long after its operation ended (like a toast).
pub(crate) const OPS_DONE_SHOWN: std::time::Duration = std::time::Duration::from_secs(5);
/// The expanded error list of one operation scrolls beyond this height.
pub(crate) const OPS_ERRORS_HEIGHT: f32 = 160.0;
/// Progress bar of the file operations in the status bar.
pub(crate) const OPS_STATUS_BAR_WIDTH: f32 = 90.0;
/// The summary text of the file operations in the status bar is cut off beyond this width.
pub(crate) const OPS_STATUS_MAX_WIDTH: f32 = 360.0;
/// Confirmation dialogs.
pub(crate) const DIALOG_WIDTH: f32 = 400.0;
/// Space between a dialog's edge and its content (Fluent 2 dialogs: 24).
pub(crate) const DIALOG_PADDING: i8 = 24;
/// The close button (X) in a dialog's top right corner and its distance from the corner.
pub(crate) const DIALOG_CLOSE_BUTTON: f32 = 28.0;
pub(crate) const DIALOG_CLOSE_INSET: f32 = 8.0;

// ---- Search, preview, dialogs (phase 9)
/// Search box at the right end of the navigation bar: share of the bar width and its limits.
pub(crate) const FIND_BOX_SHARE: f32 = 0.26;
pub(crate) const FIND_BOX_MIN_WIDTH: f32 = 180.0;
pub(crate) const FIND_BOX_MAX_WIDTH: f32 = 340.0;
/// Row of quick filter chips below the navigation bar (while the command bar is hidden).
pub(crate) const CHIPS_BAR_HEIGHT: f32 = 36.0;
/// The command bar's filter field when open, and the widest its chips get while they slide in beside it.
pub(crate) const FILTER_FIELD_WIDTH: f32 = 200.0;
pub(crate) const FILTER_CHIPS_MAX_WIDTH: f32 = 680.0;
pub(crate) const CHIP_HEIGHT: f32 = 26.0;
/// The accent line over the focused half of a split view.
pub(crate) const FOCUS_LINE: f32 = 2.0;
/// The header line above each half of a split view (folder, filter badge).
pub(crate) const HALF_HEADER_HEIGHT: f32 = 26.0;
/// Narrowest width of either half of a split view.
pub(crate) const SPLIT_MIN_WIDTH: f32 = 240.0;
/// Preview pane on the right of the list.
pub(crate) const PREVIEW_WIDTH: f32 = 320.0;
pub(crate) const PREVIEW_MIN_WIDTH: f32 = 200.0;
/// The shelf: the flyout under its command bar button (width, tallest share of the window), its rows and folder
/// headers, the space around its content, the pinned panel's height below the preview pane, the count on the
/// button, the drop zone shown while files are dragged, and how long added items fly into it.
pub(crate) const SHELF_FLYOUT_WIDTH: f32 = 340.0;
pub(crate) const SHELF_FLYOUT_MAX_SHARE: f32 = 0.7;
pub(crate) const SHELF_ROW_HEIGHT: f32 = 28.0;
pub(crate) const SHELF_GROUP_HEIGHT: f32 = 24.0;
pub(crate) const SHELF_PAD: f32 = 10.0;
pub(crate) const SHELF_PANEL_HEIGHT: f32 = 260.0;
pub(crate) const SHELF_PANEL_MIN_HEIGHT: f32 = 120.0;
pub(crate) const SHELF_BADGE: f32 = 16.0;
pub(crate) const SHELF_BADGE_FONT: f32 = 10.0;
pub(crate) const SHELF_ZONE_WIDTH: f32 = 220.0;
pub(crate) const SHELF_ZONE_HEIGHT: f32 = 56.0;
pub(crate) const SHELF_FLIGHT: f32 = 0.42;
/// The flying items shrink to this share of their size on the way into the shelf.
pub(crate) const SHELF_FLIGHT_END_SCALE: f32 = 0.55;
/// Text previews read at most this many bytes.
pub(crate) const PREVIEW_MAX_TEXT: usize = 256 * 1024;
/// Quick look window size (share of the app window).
pub(crate) const QUICK_LOOK_SHARE: f32 = 0.8;
/// Batch rename and properties dialogs.
pub(crate) const RENAME_DIALOG_WIDTH: f32 = 720.0;
pub(crate) const PROPERTIES_WIDTH: f32 = 440.0;
/// Label column of the properties dialog's grids (they line up).
pub(crate) const PROPERTIES_LABEL_WIDTH: f32 = 110.0;
/// Height of a properties row and the space between rows (compact: the dialog fits small screens).
pub(crate) const PROPERTIES_ROW: f32 = 20.0;
pub(crate) const PROPERTIES_GAP: f32 = 2.0;
/// The hash algorithm drop-down and the progress bar below it.
pub(crate) const PROPERTIES_HASH_CHOICE: f32 = 130.0;
pub(crate) const PROPERTIES_HASH_BAR: f32 = 230.0;
/// One column of the permissions grid (Read / Write / Execute check boxes).
pub(crate) const PERMISSION_CELL: f32 = 56.0;

// ---- Embedded shells (phase 10)
/// Font size of the terminal text.
pub(crate) const TERMINAL_FONT: f32 = 13.0;
/// Space between the terminal's edge and its text.
pub(crate) const TERMINAL_PAD: f32 = 6.0;
/// Strip above a tab's shells (one pill per shell).
pub(crate) const TERMINAL_STRIP_HEIGHT: f32 = 32.0;
/// Titles in the strip are cut off beyond this width.
pub(crate) const TERMINAL_PILL_MAX_TEXT: f32 = 180.0;
/// Thickness of the draggable divider between the file list and the terminals.
pub(crate) const SPLITTER_GRIP: f32 = 6.0;
/// Smallest width/height the terminals or the list next to them can be resized to.
pub(crate) const TERMINAL_MIN_SIZE: f32 = 120.0;

/// Small confirmation dialogs.
pub(crate) const CONFIRM_WIDTH: f32 = 380.0;
/// The indeterminate bar beside the hit count while a search runs.
pub(crate) const SEARCH_BUSY_WIDTH: f32 = 64.0;
/// The saved search dialog, its label column, its unit drop-downs and the date mode drop-down.
pub(crate) const SAVED_SEARCH_WIDTH: f32 = 560.0;
pub(crate) const SAVED_SEARCH_LABEL: f32 = 130.0;
pub(crate) const SAVED_SEARCH_UNIT: f32 = 84.0;
pub(crate) const SAVED_SEARCH_DATE_MODE: f32 = 170.0;
/// The size fields and the date fields of the saved search dialog.
pub(crate) const SAVED_SEARCH_NUMBER: f32 = 90.0;
pub(crate) const SAVED_SEARCH_DATE: f32 = 120.0;

// ---- Settings window (phase 11)
pub(crate) const SETTINGS_WIDTH: f32 = 940.0;
pub(crate) const SETTINGS_HEIGHT: f32 = 660.0;
/// Page list on the left.
pub(crate) const SETTINGS_NAV_WIDTH: f32 = 220.0;
/// The settings window's spacing scale: every gap and padding of its pages is one of these four.
pub(crate) const SETTINGS_SPACE_S: f32 = 4.0;
pub(crate) const SETTINGS_SPACE_M: f32 = 8.0;
pub(crate) const SETTINGS_SPACE_L: f32 = 16.0;
pub(crate) const SETTINGS_SPACE_XL: f32 = 24.0;
/// Smallest height of a setting row (title on the left, control on the right).
pub(crate) const SETTINGS_ROW_MIN_H: f32 = 52.0;
/// Help text below a check box starts under its label.
pub(crate) const SETTINGS_HELP_INDENT: f32 = 26.0;
/// Label column left of the fields of list editors (custom commands, shortcuts).
pub(crate) const SETTINGS_LABEL_WIDTH: f32 = 240.0;
pub(crate) const SETTINGS_CHOICE_WIDTH: f32 = 260.0;
/// Size of the page icons in the page list.
pub(crate) const SETTINGS_NAV_ICON: f32 = 16.0;
/// Fluent toggle switch: track size and knob diameter.
pub(crate) const SWITCH_WIDTH: f32 = 40.0;
pub(crate) const SWITCH_HEIGHT: f32 = 20.0;
pub(crate) const SWITCH_KNOB: f32 = 12.0;
/// Theme preview cards.
pub(crate) const THEME_CARD_WIDTH: f32 = 128.0;
pub(crate) const THEME_CARD_HEIGHT: f32 = 80.0;
/// Shortcut button (key cap) in the shortcut list.
pub(crate) const KEYCAP_WIDTH: f32 = 170.0;
