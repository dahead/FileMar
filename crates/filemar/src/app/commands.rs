//! Running a command (the registry in `crate::commands` only describes it): the window routes it to the part the
//! owner column names (`crate::commands::owner`). [`target`] and [`target_mut`] are the only match over the owners:
//! the part as a [`CommandTarget`], for reading its state and, through [`Root::with_part`], for running. The
//! workspace is a target of its own kind: it holds the tabs, so its read lends none.

use super::Root;
use super::active_list;
use super::compare;
use super::dialog;
use super::file_ops;
use super::frame;
use super::item_actions;
use super::menus;
use super::nav_pane;
use super::navigator;
use super::palette;
use super::part::{CommandTarget, OwnTabs, PartAt, WinRead};
use super::preview;
use super::search_ui;
use super::shelf;
use super::status_bar;
use super::window_link;
use super::workspace;
use super::workspace::Workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command, Kind, Owner};
use gpui::{App, Context, Window};

/// A part that owns commands, for reading its state.
pub(super) enum Target<'a> {
    Part(&'a dyn CommandTarget),
    Workspace(&'a Workspace),
}

impl Target<'_> {
    /// [`CommandTarget::enabled`] of the part.
    pub(super) fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        match self {
            Target::Part(part) => part.enabled(cmd, read, cx),
            Target::Workspace(w) => CommandTarget::<OwnTabs>::enabled(*w, cmd, read, cx),
        }
    }

    /// [`CommandTarget::checked`] of the part.
    pub(super) fn checked(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
        match self {
            Target::Part(part) => part.checked(cmd, read, cx),
            Target::Workspace(w) => CommandTarget::<OwnTabs>::checked(*w, cmd, read, cx),
        }
    }
}

/// A part's accessor that runs commands ([`Root::with_part`]).
pub(super) enum TargetAt {
    Part(PartAt<dyn CommandTarget>),
    Workspace,
}

/// The part that owns commands of `owner`, for reading its state, with what it may read of the window.
pub(super) fn target(root: &Root, owner: Owner) -> (Target<'_>, WinRead<'_>) {
    let part: &dyn CommandTarget = match owner {
        Owner::Preview => root.panes.preview(),
        Owner::StatusBar => root.bars.status(),
        Owner::Shelf => root.panes.shelf(),
        Owner::Palette => root.bars.palette(),
        Owner::Search => root.actions.search(),
        Owner::Compare => root.actions.compare(),
        Owner::Menus => root.bars.menus(),
        Owner::Frame => root.bars.frame(),
        Owner::Pane => root.panes.pane(),
        Owner::Link => &root.link,
        Owner::Navigator => &root.navigator,
        Owner::Transfers => &root.transfers,
        Owner::Workspace => return (Target::Workspace(&root.workspace), root.win_read()),
        Owner::Dialogs => &root.dialogs,
        Owner::List => root.actions.list(),
        Owner::Items => root.actions.items(),
    };
    (Target::Part(part), root.win_read())
}

/// The accessor of the part that owns commands of `owner`, for [`Root::with_part`].
pub(super) fn target_mut(owner: Owner) -> TargetAt {
    /// The part's own accessor, its part seen as a command target.
    macro_rules! as_target {
        ($at:path) => {{
            fn at(root: &mut Root) -> (&mut (dyn CommandTarget + 'static), WinRead<'_>) {
                let (part, read) = $at(root);
                (part, read)
            }
            at
        }};
    }
    TargetAt::Part(match owner {
        Owner::Preview => as_target!(preview::at),
        Owner::StatusBar => as_target!(status_bar::at),
        Owner::Shelf => as_target!(shelf::at),
        Owner::Palette => as_target!(palette::at),
        Owner::Search => as_target!(search_ui::at),
        Owner::Compare => as_target!(compare::at),
        Owner::Menus => as_target!(menus::at),
        Owner::Frame => as_target!(frame::at),
        Owner::Pane => as_target!(nav_pane::at),
        Owner::Link => as_target!(window_link::at),
        Owner::Navigator => as_target!(navigator::at),
        Owner::Transfers => as_target!(file_ops::at),
        Owner::Workspace => return TargetAt::Workspace,
        Owner::Dialogs => as_target!(dialog::at),
        Owner::List => as_target!(active_list::at),
        Owner::Items => as_target!(item_actions::at),
    })
}

impl Root {
    pub(crate) fn run_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        if self.bars.frame().overlay().is_some() {
            return;
        }
        // Zoom acts on the pane with the keyboard: the navigation pane zooms whatever the list could do.
        if let Cmd::Zoom(_) = cmd
            && self.panes.pane().sidebar_focus().is_focused(window)
        {
            return self.with_part(nav_pane::at, window, cx, |p, wcx| p.run(cmd, wcx));
        }
        if !self.command_enabled(cmd, cx) {
            return;
        }
        if run_rule(self, cmd, window, cx) {
        } else if let Kind::Toggle(toggle) = Command::get(cmd).kind {
            // Every window and list follows the settings.
            SettingsStore::change(cx, toggle.flip);
        } else {
            let owner = crate::commands::owner(cmd);
            match target_mut(owner) {
                TargetAt::Part(at) => self.with_part(at, window, cx, |part, wcx| part.run(cmd, wcx)),
                TargetAt::Workspace => self.with_part(workspace::at, window, cx, |w, wcx| w.run(cmd, wcx)),
            }
        }
        cx.notify();
    }
}

/// The window's rules for running an enabled command before its owner does; returns whether one took it.
fn run_rule(root: &mut Root, cmd: Cmd, window: &mut Window, cx: &mut Context<Root>) -> bool {
    match crate::commands::owner(cmd) {
        // Nothing of the file operations and the item actions while a dialog of the file operations is open.
        Owner::Transfers => root.transfers.dialogs.is_open(),
        Owner::Items => root.transfers.dialogs.is_open() && super::item_actions::waits_for_ops(cmd),
        // Open and Rename on the navigation pane's row while they run from the pane (else they act on the list):
        // Open shows the row's folder or opens its file; Rename turns its name into a field (Rename again selects
        // the next part of the name).
        Owner::List => match (cmd, root.panes.pane().pane_target().cloned()) {
            (Cmd::Open, Some(row)) => {
                root.with_part(nav_pane::at, window, cx, |p, wcx| p.act(row.open_action(), wcx));
                true
            }
            (Cmd::Rename, Some(row)) => {
                root.with_part(nav_pane::at, window, cx, |p, wcx| p.rename_row(&row, wcx));
                true
            }
            _ => false,
        },
        _ => false,
    }
}
