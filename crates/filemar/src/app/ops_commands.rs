//! What the file operation commands do (clipboard, delete, undo, archives, open externally, folder colors). Called
//! from `Root::run_command` for every command of this area; disabled commands and commands while a dialog of the
//! file operations is open do nothing.

use super::Root;
use crate::commands::{Cmd, NO_FOLDER_COLOR};
use crate::shared::Shared;
use filemar_core::file_ops::OpKind;
use filemar_core::folder_colors::PALETTE;
use gpui::{BorrowAppContext as _, Context, Window};

impl Root {
    pub(super) fn run_ops_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        // `run_command` let it through `command_enabled` already.
        if self.fops.dialog().is_some() {
            return;
        }
        match cmd {
            Cmd::Undo => {
                self.undo(window, cx);
            }
            Cmd::Redo => {
                self.redo(window, cx);
            }
            Cmd::Delete => self.delete_selected(false, window, cx),
            Cmd::DeletePermanently => self.delete_selected(true, window, cx),
            Cmd::Cut => self.copy_to_clipboard(true, window, cx),
            Cmd::Copy => self.copy_to_clipboard(false, window, cx),
            // Into the shown folder, or into the pane's folder Paste acts on.
            Cmd::Paste => self.paste(self.pane_target().map(|row| row.path.clone()), window, cx),
            Cmd::PasteIntoFolder => {
                let folder = match self.pane_target() {
                    Some(row) => Some(row.path.clone()),
                    None => self.selected_single_folder(cx),
                };
                if let Some(folder) = folder {
                    self.paste(Some(folder), window, cx);
                }
            }
            Cmd::ExtractHere => self.extract_here(cx),
            Cmd::ExtractTo => self.open_extract_to(window, cx),
            Cmd::CompressToZip => self.compress_selected(cx),
            Cmd::CreateShortcut => self.create_shortcuts(cx),
            Cmd::OpenWith => self.open_with(window, cx),
            Cmd::RunAsAdmin => self.run_as_admin(cx),
            Cmd::ShowMoreOptions => self.show_native_menu(window, cx),
            Cmd::OpenInSystemFileManager => self.open_in_system_file_manager(cx),
            Cmd::OpenInTerminal => self.open_in_terminal(cx),
            Cmd::CopyToOtherHalf | Cmd::MoveToOtherHalf => {
                let kind = if cmd == Cmd::CopyToOtherHalf { OpKind::Copy } else { OpKind::Move };
                if let Some(target) = self.other_half_folder() {
                    self.transfer_selection_to(kind, target, cx);
                }
            }
            Cmd::CopyTo => self.open_transfer_to(OpKind::Copy, window, cx),
            Cmd::MoveTo => self.open_transfer_to(OpKind::Move, window, cx),
            Cmd::FolderColor(index) => self.set_folder_color(index, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Sets (or with [`NO_FOLDER_COLOR`] removes) the color of the folders an item command acts on.
    fn set_folder_color(&mut self, index: u8, cx: &mut Context<Self>) {
        let Some(picked) = self.picked(cx) else { return };
        let folders: Vec<_> = picked.items.into_iter().filter(|(_, dir)| *dir).map(|(p, _)| p).collect();
        let color = (index != NO_FOLDER_COLOR).then(|| PALETTE[index as usize % PALETTE.len()].1);
        cx.update_global::<Shared, _>(|shared, cx| {
            for path in &folders {
                shared.settings.folder_colors.set(path, color);
            }
            shared.save_settings(cx);
        });
    }
}
