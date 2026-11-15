//! The kinds the messages between the plugin host and filemar carry as numbers: what a file operation, a tab or
//! list action, the place of a menu entry, a provider, a way of selecting, a setting and a dialog are, and how work
//! of a plugin shows. They are the host's and filemar's alone: the plugin API names each with a function or a
//! struct of its own.

/// File operations ([`super::Action`]'s file operations).
pub const OP_COPY: u32 = 1;
pub const OP_MOVE: u32 = 2;
pub const OP_TRASH: u32 = 3;
pub const OP_DELETE: u32 = 4;
pub const OP_RENAME: u32 = 5;
pub const OP_COPY_AS: u32 = 6;
pub const OP_RENAME_MANY: u32 = 7;
pub const OP_COMPRESS: u32 = 8;
pub const OP_EXTRACT: u32 = 9;
pub const OP_NEW_FOLDER: u32 = 10;
pub const OP_NEW_FILE: u32 = 11;
pub const OP_LINK: u32 = 12;
pub const OP_SYMLINK: u32 = 13;
pub const OP_RESTORE: u32 = 14;
pub const OP_EMPTY_TRASH: u32 = 15;
pub const OP_SET_ATTRIBUTES: u32 = 16;

/// Actions on a tab or one of its lists.
pub const TAB_ACTIVATE: u32 = 1;
pub const TAB_CLOSE: u32 = 2;
pub const TAB_PIN: u32 = 3;
pub const TAB_UNPIN: u32 = 4;
pub const TAB_TO_GROUP: u32 = 5;
pub const TAB_NEW_GROUP: u32 = 6;
pub const TAB_UNGROUP: u32 = 7;
pub const TAB_RENAME_GROUP: u32 = 8;
pub const TAB_SET_VIEW: u32 = 9;
pub const TAB_SET_SORT: u32 = 10;
pub const TAB_SET_GROUP_BY: u32 = 11;
pub const TAB_SET_FILTER: u32 = 12;

/// The places of context menu entries.
pub const MENU_FILES: u32 = 1 << 0;
pub const MENU_FOLDERS: u32 = 1 << 1;
pub const MENU_BACKGROUND: u32 = 1 << 2;
pub const MENU_DRIVES: u32 = 1 << 3;
pub const MENU_SIDEBAR: u32 = 1 << 4;

/// The kinds of providers of requests about files.
pub const PROVIDER_ICON: u32 = 1;
pub const PROVIDER_THUMBNAIL: u32 = 2;
pub const PROVIDER_PREVIEW: u32 = 3;
pub const PROVIDER_PROPERTIES: u32 = 4;
pub const PROVIDER_VIEWER: u32 = 6;
/// A provider of previews or Properties answers for folders too.
pub const PROVIDE_FOLDERS: u32 = 1 << 0;

/// The ways of selecting.
pub const SELECT_PATHS: u32 = 0;
pub const SELECT_ALL: u32 = 1;
pub const SELECT_NONE: u32 = 2;
pub const SELECT_INVERT: u32 = 3;
pub const SELECT_PATTERN: u32 = 4;

/// The kinds of settings on a plugin's page.
pub const SETTING_BOOL: u32 = 1;
pub const SETTING_TEXT: u32 = 2;
pub const SETTING_NUMBER: u32 = 3;
pub const SETTING_CHOICE: u32 = 4;

/// The kinds of dialogs without controls (a form is `protocol::DIALOG_FORM`).
pub const DIALOG_MESSAGE: u32 = 1;
pub const DIALOG_QUESTION: u32 = 2;

/// How work of a plugin's own shows: the user can cancel it, and as a bar in the status bar instead of a card.
pub const PROGRESS_CANCELLABLE: u32 = 1 << 0;
pub const PROGRESS_STATUS_BAR: u32 = 1 << 1;
