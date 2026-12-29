//! Every size, radius and duration of the UI in one place (Windows 11 / Fluent proportions, logical points).
//! Widgets read these constants instead of using numbers of their own.

use std::time::Duration;

/// Title bar with the tabs.
pub const TITLE_BAR_HEIGHT: f32 = 40.0;
/// Width of one caption button (minimize, maximize, close) – Windows 11 uses 46.
pub const CAPTION_BUTTON_WIDTH: f32 = 46.0;
/// Free space left of the tabs: room to grab the window and to drop tabs (`filemar-ui` §3).
pub const TITLE_BAR_LEFT_GAP: f32 = 40.0;
/// Free space left of the tabs where the system draws its window buttons there (macOS).
pub const TITLE_BAR_SYSTEM_BUTTONS_GAP: f32 = 84.0;
/// Where the first of the system's window buttons lies in the title bar: centers the row in [`TITLE_BAR_HEIGHT`].
pub const SYSTEM_BUTTONS_ORIGIN: (f32, f32) = (13.0, 13.0);
/// Minimum free space between the last tab and the caption buttons.
pub const TITLE_BAR_RIGHT_GAP: f32 = 48.0;

pub const MENU_BAR_HEIGHT: f32 = 28.0;
pub const STATUS_BAR_HEIGHT: f32 = 26.0;
/// Text fields, buttons, combo boxes.
pub const CONTROL_HEIGHT: f32 = 32.0;
/// Space above and below the lines of a multi-line text field.
pub const TEXT_AREA_PADDING: f32 = 6.0;
/// Menu entries.
pub const MENU_ITEM_HEIGHT: f32 = 28.0;
/// How far an indented menu entry (below a header) starts in.
pub const MENU_INDENT: f32 = 16.0;
pub const MENU_MIN_WIDTH: f32 = 220.0;
/// Side of a menu entry's icon (the views' modes).
pub const MENU_ICON_SIZE: f32 = 16.0;

/// Inner edge of the window where dragging resizes it (undecorated window).
pub const RESIZE_BORDER: f32 = 6.0;

pub const FONT_BODY: f32 = 14.0;
pub const FONT_SMALL: f32 = 12.0;
/// Line height of the bars' and the sidebar's labels: even like their rows, so text sits on the icons' center line
/// instead of a pixel above it.
pub const LINE_LABEL: f32 = 20.0;
/// Lines of painted lists: this many times the font size. Tight: names under icons get two lines in a fixed cell.
pub const LINE_LIST: f32 = 1.25;
/// Bold names on maps (the metro map's stations) and the name of a map's top.
pub const FONT_MAP: f32 = 15.0;
pub const FONT_MAP_TITLE: f32 = 19.0;
pub const FONT_HEADING: f32 = 20.0;
pub const FONT_MONO: f32 = 13.0;

/// A submenu opens (or closes for another entry) once the pointer rests this long (Windows' default), so a diagonal
/// move towards a submenu's entries does not close it.
pub const MENU_HOVER_DELAY: Duration = Duration::from_millis(400);
/// Holding the back or forward button this long opens its history menu, like the browsers.
pub const LONG_PRESS: Duration = Duration::from_millis(500);

// Durations of the functional animations (ease-out), `filemar-ui` §4.
/// Hover/press fades.
pub const MOTION_FAST: Duration = Duration::from_millis(83);
/// Small moves: tabs sliding aside, items gliding into place.
pub const MOTION_MOVE: Duration = Duration::from_millis(150);
/// Collapse/expand (tab groups).
pub const MOTION_COLLAPSE: Duration = Duration::from_millis(200);
/// One page taking the place of another when the user goes somewhere.
pub const PAGE_TURN: Duration = Duration::from_millis(250);
/// How far both pages move meanwhile.
pub const PAGE_TURN_TRAVEL: f32 = 72.0;
/// How long the old page stands at most while the new one has nothing to show yet.
pub const PAGE_HOLD: Duration = Duration::from_millis(100);
/// How long a list that shows other items holds back the icons that arrive, at most, to bring them in together.
pub const ICON_GATHER: Duration = Duration::from_millis(180);
/// The same when another view shows the items, whose icons were on screen just before.
pub const VIEW_GATHER: Duration = Duration::from_millis(60);
/// Icons that arrive later begin to fade in at multiples of this time, so those that come one by one form groups.
pub const ICON_BEAT: Duration = Duration::from_millis(120);
/// A thumbnail scrolled into view that comes within this time after it was asked for only had to be read, and is
/// shown at once instead of fading in.
pub const PROMPT_THUMBNAIL: Duration = Duration::from_millis(150);
/// How long after a thumbnail was asked for its place stays empty before the type's icon stands in for it.
pub const STAND_IN_DELAY: Duration = Duration::from_millis(450);
/// How long a folder is read before its tab shows that it loads.
pub const LOADING_DELAY: Duration = Duration::from_millis(250);
/// An icon fading in.
pub const ICON_FADE: Duration = Duration::from_millis(220);
/// One turn of a spinner (search, preview loading).
pub const SPINNER_PERIOD: Duration = Duration::from_millis(900);
/// One pass of the busy bar's segment (work of unknown length).
pub const BUSY_PERIOD: Duration = Duration::from_millis(1200);
/// Frame interval of animations on software rendering without a GPU (20 frames/s).
pub const LOW_FRAME_RATE_INTERVAL: Duration = Duration::from_millis(50);

// ---- File list (phase 5)
/// Row of the details view (Windows 11 Explorer: 28–32).
pub const LIST_ROW_HEIGHT: f32 = 28.0;
pub const LIST_HEADER_HEIGHT: f32 = 30.0;
/// Half the width of the sort chevron at a header cell's right edge, and the gap between it and the label.
pub const SORT_ARROW_HALF: f32 = 4.0;
pub const SORT_ARROW_GAP: f32 = 6.0;
/// Small icons (details, list).
pub const ICON_SMALL: f32 = 16.0;
/// Horizontal padding inside a cell.
pub const CELL_PAD: f32 = 8.0;
/// Space between icon and name.
pub const ICON_GAP: f32 = 8.0;
/// Diameter of a tag's color dot, the step between overlapping dots, and the gap between a name and its dots.
pub const TAG_DOT: f32 = 9.0;
pub const TAG_DOT_STEP: f32 = 5.0;
pub const TAG_GAP: f32 = 6.0;
/// Narrowest a details column can get by resizing.
pub const COLUMN_MIN_WIDTH: f32 = 40.0;
/// Pointer distance from a column border that grabs it for resizing.
pub const COLUMN_GRIP: f32 = 4.0;
/// Column width and row height of the list view.
pub const LIST_COLUMN_WIDTH: f32 = 260.0;
pub const LIST_ITEM_HEIGHT: f32 = 26.0;
/// Zoomed details/list rows: icon + this much height (tiles: twice as much).
pub const ZOOM_ROW_PAD: f32 = 12.0;
/// Tiles: cell size and icon.
pub const TILE_WIDTH: f32 = 280.0;
pub const TILE_HEIGHT: f32 = 68.0;
pub const TILE_ICON: f32 = 48.0;
/// Space between the lines of a tile.
pub const TILE_LINE_GAP: f32 = 2.0;
/// Icon views: cell = icon + this much width, icon + text lines below.
pub const ICON_CELL_EXTRA_WIDTH: f32 = 44.0;
pub const ICON_CELL_TEXT_HEIGHT: f32 = 52.0;
/// Gap between cells of the grid views.
pub const GRID_GAP: f32 = 4.0;
/// Inner margin around the items of every view.
pub const LIST_MARGIN: f32 = 4.0;
/// Rubber band near the list edge: scroll speed in points per second at the edge.
pub const AUTOSCROLL_SPEED: f32 = 900.0;
/// Type-ahead: typing after this pause starts a new search.
pub const TYPE_AHEAD_RESET: Duration = Duration::from_secs(1);
/// Hidden items are drawn with this opacity.
pub const HIDDEN_OPACITY: f32 = 0.6;

// ---- Tabs, navigation, sidebar (phase 6)
/// Distance from the top of the title bar to the top of a tab.
pub const TAB_TOP_GAP: f32 = 6.0;
pub const TAB_MAX_WIDTH: f32 = 240.0;
/// Narrowest tab: icon (and the close button of the active tab).
pub const TAB_MIN_WIDTH: f32 = 100.0;
/// Below this width only the active tab shows its close button.
pub const TAB_CLOSE_MIN_WIDTH: f32 = 96.0;
/// Opacity of the group color behind an inactive member tab.
pub const TAB_GROUP_TINT: f32 = 0.10;
/// Opacity of the folder color behind an inactive tab outside groups.
pub const TAB_FOLDER_TINT: f32 = 0.16;
pub const TAB_PAD: f32 = 10.0;
/// Width of a pinned tab (icon only).
pub const TAB_PINNED_WIDTH: f32 = 2.0 * TAB_PAD + ICON_SMALL;
pub const TAB_CLOSE_SIZE: f32 = 20.0;
/// The handle before the halves of a split view in the tab bar (its icon; dragging it moves the pair).
pub const PAIR_HANDLE_WIDTH: f32 = 26.0;
pub const NEW_TAB_BUTTON: f32 = 28.0;
pub const GROUP_CHIP_HEIGHT: f32 = 22.0;
pub const GROUP_CHIP_PAD: f32 = 9.0;
/// Chip of an unnamed group (a colored dot).
pub const GROUP_CHIP_DOT: f32 = 22.0;
pub const GROUP_LINE: f32 = 3.0;
/// Space between a group chip and its neighbors.
pub const GROUP_CHIP_MARGIN: f32 = 4.0;
/// Dragging a tab this far above or below the tab bar detaches it (new window or another window).
pub const TAB_DETACH_DISTANCE: f32 = 40.0;
/// Navigation bar below the title bar (back, forward, up, address).
pub const NAV_BAR_HEIGHT: f32 = 44.0;
pub const NAV_BUTTON: f32 = 32.0;
/// Command bar below the address row: height, button size, inner padding, drop-down arrow.
/// Resize grip at the right end of the status bar.
pub const RESIZE_GRIP: f32 = 16.0;
pub const COMMAND_BAR_HEIGHT: f32 = 38.0;
pub const TOOL_BUTTON: f32 = 32.0;
pub const TOOL_PADDING: f32 = 8.0;
pub const TOOL_CHEVRON: f32 = 14.0;
/// The least width of the command bar's zoom button while it shows a zoom level ("100 %").
pub const TOOL_ZOOM_LEVEL: f32 = 52.0;
/// Below this window width the command bar drops the labels of New, Sort and View.
pub const COMMAND_BAR_COMPACT: f32 = 720.0;
/// Breadcrumb chevron button (opens the subfolder picker).
pub const CRUMB_CHEVRON: f32 = 20.0;
pub const PICKER_MAX_HEIGHT: f32 = 420.0;
pub const SIDEBAR_WIDTH: f32 = 220.0;
pub const SIDEBAR_MIN_WIDTH: f32 = 140.0;
pub const SIDEBAR_ROW_HEIGHT: f32 = 28.0;
pub const SIDEBAR_INDENT: f32 = 16.0;

// ---- File operations (phase 7)
/// Width of a card at the bottom of the file list (file operations, small jobs); narrow windows shrink it.
pub const OPS_CARD_WIDTH: f32 = 560.0;
/// A card's icon column (16 px icon and gap): the lines below its header start here.
pub const OPS_CARD_INDENT: f32 = 26.0;
/// Height of a card's compact buttons and icon buttons.
pub const OPS_CARD_BUTTON: f32 = 28.0;
/// Side padding of the jobs view (its bar and list).
pub const JOBS_PAD: f32 = 16.0;
/// From this many cards on, one summary card stands for them and the single cards fold out above it.
pub const OPS_STACK_FROM: usize = 3;
/// The folded-out single cards scroll beyond this share of the window's height.
pub const OPS_STACK_MAX_SHARE: f32 = 0.5;
/// A finished card without errors goes away this long after its operation ended (like a toast).
pub const OPS_DONE_SHOWN: Duration = Duration::from_secs(5);
/// The expanded error list of one operation scrolls beyond this height.
pub const OPS_ERRORS_HEIGHT: f32 = 160.0;
/// Progress bar of the file operations in the status bar.
pub const OPS_STATUS_BAR_WIDTH: f32 = 90.0;
/// The summary text of the file operations in the status bar is cut off beyond this width.
pub const OPS_STATUS_MAX_WIDTH: f32 = 360.0;
/// Confirmation dialogs.
pub const DIALOG_WIDTH: f32 = 400.0;
/// Space between a dialog's edge and its content (Fluent 2 dialogs: 24).
pub const DIALOG_PADDING: i8 = 24;

// ---- Search, preview, dialogs (phase 9)
/// Search box at the right end of the navigation bar: share of the bar width and its limits.
pub const FIND_BOX_SHARE: f32 = 0.26;
pub const FIND_BOX_MIN_WIDTH: f32 = 180.0;
pub const FIND_BOX_MAX_WIDTH: f32 = 340.0;
/// Row of quick filter chips below the navigation bar (while the command bar is hidden).
pub const CHIPS_BAR_HEIGHT: f32 = 36.0;
/// The command bar's filter field when open, and the widest its chips get while they slide in beside it.
pub const FILTER_FIELD_WIDTH: f32 = 200.0;
pub const FILTER_CHIPS_MAX_WIDTH: f32 = 680.0;
pub const CHIP_HEIGHT: f32 = 26.0;
/// The accent line over the focused half of a split view.
pub const FOCUS_LINE: f32 = 2.0;
/// The header line above each half of a split view (folder, filter badge).
pub const HALF_HEADER_HEIGHT: f32 = 26.0;
/// Narrowest width of either half of a split view.
pub const SPLIT_MIN_WIDTH: f32 = 240.0;
/// Preview pane on the right of the list.
pub const PREVIEW_WIDTH: f32 = 320.0;
pub const PREVIEW_MIN_WIDTH: f32 = 200.0;
/// The shelf: the flyout under its command bar button (width, tallest share of the window), its rows and folder
/// headers, the space around its content, the pinned panel's height below the preview pane, the count on the
/// button, the drop zone shown while files are dragged, and how long added items fly into it.
pub const SHELF_FLYOUT_WIDTH: f32 = 340.0;
pub const SHELF_FLYOUT_MAX_SHARE: f32 = 0.7;
pub const SHELF_ROW_HEIGHT: f32 = 28.0;
pub const SHELF_GROUP_HEIGHT: f32 = 24.0;
pub const SHELF_PAD: f32 = 10.0;
pub const SHELF_PANEL_HEIGHT: f32 = 260.0;
pub const SHELF_PANEL_MIN_HEIGHT: f32 = 120.0;
pub const SHELF_BADGE: f32 = 16.0;
pub const SHELF_BADGE_FONT: f32 = 10.0;
pub const SHELF_ZONE_WIDTH: f32 = 220.0;
pub const SHELF_ZONE_HEIGHT: f32 = 56.0;
pub const SHELF_FLIGHT: Duration = Duration::from_millis(420);
/// The flying items shrink to this share of their size on the way into the shelf.
pub const SHELF_FLIGHT_END_SCALE: f32 = 0.55;
/// Text previews read at most this many bytes.
pub const PREVIEW_MAX_TEXT: usize = 256 * 1024;
/// Quick look window size (share of the app window).
pub const QUICK_LOOK_SHARE: f32 = 0.8;
/// Batch rename and properties dialogs.
pub const RENAME_DIALOG_WIDTH: f32 = 720.0;
pub const PROPERTIES_WIDTH: f32 = 440.0;
/// Label column of the properties dialog's grids (they line up).
pub const PROPERTIES_LABEL_WIDTH: f32 = 110.0;
/// Height of a properties row and the space between rows (compact: the dialog fits small screens).
pub const PROPERTIES_ROW: f32 = 20.0;
pub const PROPERTIES_GAP: f32 = 2.0;
/// The hash algorithm drop-down and the progress bar below it.
pub const PROPERTIES_HASH_CHOICE: f32 = 130.0;
pub const PROPERTIES_HASH_BAR: f32 = 230.0;
/// One column of the permissions grid (Read / Write / Execute check boxes).
pub const PERMISSION_CELL: f32 = 56.0;

// ---- Embedded shells (phase 10)
/// Font size of the terminal text.
pub const TERMINAL_FONT: f32 = 13.0;
/// Space between the terminal's edge and its text.
pub const TERMINAL_PAD: f32 = 6.0;
/// Strip above a tab's shells (one pill per shell).
pub const TERMINAL_STRIP_HEIGHT: f32 = 32.0;
/// Titles in the strip are cut off beyond this width.
pub const TERMINAL_PILL_MAX_TEXT: f32 = 180.0;
/// Thickness of the draggable divider between the file list and the terminals.
pub const SPLITTER_GRIP: f32 = 6.0;
/// Smallest width/height the terminals or the list next to them can be resized to.
pub const TERMINAL_MIN_SIZE: f32 = 120.0;

/// Small confirmation dialogs.
pub const CONFIRM_WIDTH: f32 = 380.0;
/// The saved search dialog's width when first opened and the narrowest its grip leaves, its label column, its unit
/// drop-downs and the date mode drop-down.
pub const SAVED_SEARCH_WIDTH: f32 = 680.0;
pub const SAVED_SEARCH_MIN_WIDTH: f32 = 560.0;
pub const SAVED_SEARCH_LABEL: f32 = 130.0;
pub const SAVED_SEARCH_UNIT: f32 = 84.0;
pub const SAVED_SEARCH_DATE_MODE: f32 = 170.0;
/// The size fields and the date fields of the saved search dialog.
pub const SAVED_SEARCH_NUMBER: f32 = 90.0;
pub const SAVED_SEARCH_DATE: f32 = 120.0;

// ---- Settings window (phase 11)
pub const SETTINGS_WIDTH: f32 = 940.0;
pub const SETTINGS_HEIGHT: f32 = 660.0;
/// Page list on the left.
pub const SETTINGS_NAV_WIDTH: f32 = 220.0;
/// The settings window's spacing scale: every gap and padding of its pages is one of these four.
pub const SETTINGS_SPACE_S: f32 = 4.0;
pub const SETTINGS_SPACE_M: f32 = 8.0;
pub const SETTINGS_SPACE_L: f32 = 16.0;
pub const SETTINGS_SPACE_XL: f32 = 24.0;
/// Smallest height of a setting row (title on the left, control on the right).
pub const SETTINGS_ROW_MIN_H: f32 = 52.0;
/// Help text below a check box starts under its label.
pub const SETTINGS_HELP_INDENT: f32 = 26.0;
/// Label column left of the fields of list editors (custom commands, shortcuts).
pub const SETTINGS_LABEL_WIDTH: f32 = 240.0;
pub const SETTINGS_CHOICE_WIDTH: f32 = 260.0;
/// Size of the page icons in the page list.
pub const SETTINGS_NAV_ICON: f32 = 16.0;
/// Toggle switch: the size of its track.
pub const SWITCH_WIDTH: f32 = 40.0;
pub const SWITCH_HEIGHT: f32 = 20.0;
/// Theme preview cards.
pub const THEME_CARD_WIDTH: f32 = 134.0;
pub const THEME_CARD_HEIGHT: f32 = 84.0;
/// Shortcut button (key cap) in the shortcut list.
pub const KEYCAP_WIDTH: f32 = 170.0;
