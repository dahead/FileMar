//! The command line in the style of explorer.exe, so filemar can stand in for Explorer: a folder, `/select,<item>`
//! ("Show in folder" of other programs), `/e,`, `/root,`, `/n`, `/separate`, `/idlist` (accepted, ignored),
//! `shell:Downloads` and other shell folders, `::{CLSID}` and `file:` URLs. What filemar cannot show (Control Panel,
//! Recycle Bin, …) is handed back to the system's file manager.
//!
//! [`parse`] reads the tokens, [`resolve`] turns them into a [`Target`] (the platform's lookups come in as a
//! [`LaunchLookup`]), and [`Target::to_forward`] / [`Target::from_forward`] carry a resolved target to the running instance,
//! so it never resolves relative paths against its own working folder or looks at the disk.
//!
//! [`ShellInfo`] and [`CustomShell`] are the shells filemar starts in its terminals (detected by the platform, added by
//! the user); [`cd_command`] is how a shell is told to change its folder.

mod args;
mod resolve;
mod shell;
mod tokens;
mod url;

pub use args::{Args, FROM_PID_SWITCH, NEW_WINDOW_SWITCH};
pub use resolve::{LaunchLookup, Target, resolve};
pub use shell::{
    CustomShell, CustomShellId, ShellFamily, ShellId, ShellInfo, cd_command, find as find_shell, shell_choice,
    with_custom as with_custom_shells,
};
pub use tokens::{from_argv, from_raw, parse};
pub(crate) use url::file_url_to_path;
