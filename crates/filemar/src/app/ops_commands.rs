//! What the file operation commands do (clipboard, delete, undo, archives, open externally, folder colors). Called
//! from `Root::run_command` for every command of this area; disabled commands and commands while a dialog of the
//! file operations is open do nothing.

use super::Root;
use crate::commands::{Cmd, NO_FOLDER_COLOR};
use crate::shared::Shared;
use filemar_core::file_ops::OpKind;
use filemar_core::file_ops::links::LinkKind;
use filemar_core::folder_colors::PALETTE;
use gpui::{BorrowAppContext as _, Context, Window};

impl Root {
    pub(super) fn run_ops_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        if self.fops.dialog.is_some() || !self.ops_command_enabled(cmd, cx) {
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
            Cmd::ShowFileOperations => self.fops.panel_open = true,
            Cmd::Cut => self.copy_to_clipboard(true, window, cx),
            Cmd::Copy => self.copy_to_clipboard(false, window, cx),
            Cmd::Paste => self.paste(None, None, window, cx),
            Cmd::PasteAsLink => self.paste(None, Some(LinkKind::Symbolic), window, cx),
            Cmd::PasteAsHardLink => self.paste(None, Some(LinkKind::Hard), window, cx),
            Cmd::PasteIntoFolder => {
                if let Some(folder) = self.selected_single_folder(cx) {
                    self.paste(Some(folder), None, window, cx);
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
            Cmd::CopyToSecondList | Cmd::MoveToSecondList => {
                let kind = if cmd == Cmd::CopyToSecondList { OpKind::Copy } else { OpKind::Move };
                if let Some(target) = self.second_list_folder(cx) {
                    self.transfer_selection_to(kind, target, cx);
                }
            }
            Cmd::FolderColor(index) => self.set_folder_color(index, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Sets (or with [`NO_FOLDER_COLOR`] removes) the color of the selected folders.
    fn set_folder_color(&mut self, index: u8, cx: &mut Context<Self>) {
        let Some(list) = self.active_list() else { return };
        let folders: Vec<_> =
            list.read(cx).selected_items().into_iter().filter(|(_, dir)| *dir).map(|(p, _)| p).collect();
        let color = (index != NO_FOLDER_COLOR).then(|| PALETTE[index as usize % PALETTE.len()].1);
        cx.update_global::<Shared, _>(|shared, _| {
            for path in &folders {
                shared.settings.folder_colors.set(path, color);
            }
            shared.save_settings();
        });
    }
}
