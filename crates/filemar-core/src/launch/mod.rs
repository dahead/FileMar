//! The command line in the style of explorer.exe, so filemar can stand in for Explorer: a folder, `/select,<item>`
//! ("Show in folder" of other programs), `/e,`, `/root,`, `/n`, `/separate`, `/idlist` (accepted, ignored),
//! `shell:Downloads` and other shell folders, `::{CLSID}` and `file:` URLs. What filemar cannot show (Control Panel,
//! Recycle Bin, …) is handed back to the system's file manager.
//!
//! [`parse`] reads the tokens and the [`Switch`]es, [`resolve`] turns them into a [`Target`] (the platform's lookups
//! come in as a [`LaunchLookup`]), and a [`Forwarded`] message carries a resolved target to the running instance, so
//! it never resolves relative paths against its own working folder or looks at the disk. The message also says which
//! copy of filemar sent it ([`ProgramCopy`]), so an older running copy makes way for a newer one.
//!
//! [`ShellInfo`] and [`CustomShell`] are the shells filemar starts in its terminals (detected by the platform, added by
//! the user); [`cd_command`] is how a shell is told to change its folder.

mod args;
mod copy;
mod resolve;
mod shell;
mod tokens;

pub use args::{Args, ExplorerSwitch, Switch};
pub use copy::ProgramCopy;
pub use resolve::{Forwarded, LaunchLookup, Selection, THIS_PC_CLSID, Target, resolve, resolve_shown};
pub use shell::{
    CustomShell, CustomShellId, ShellFamily, ShellId, ShellInfo, ShellName, cd_command, find as find_shell,
    shell_choice, with_custom as with_custom_shells,
};
pub use tokens::{from_argv, from_raw, parse};
