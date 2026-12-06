//! The window's commands that belong to a view ([`Cmd::ForView`]): the views declare them in their specs
//! (`filemar_view::view_cmd::ViewCmdSpec`), the shown view runs and answers them.

use super::cmd::Cmd;
use filemar_view::view_cmd::ViewCmd;

impl Cmd {
    /// The view command this command is; `None`: not a command of a view.
    pub(crate) fn view_cmd(self) -> Option<ViewCmd> {
        match self {
            Cmd::ForView(cmd) => Some(cmd),
            _ => None,
        }
    }
}
