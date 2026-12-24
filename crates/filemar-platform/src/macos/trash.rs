//! Moving items to macOS' trash ([`FileManagerTrash`]). Bringing them back is not built yet: the Finder does it.

use crate::common::trash::delete;
use filemar_fs::transfer::{OpError, Trash};
use std::path::PathBuf;
use trash::TrashContext;
use trash::macos::{DeleteMethod, TrashContextExtMacos as _};

/// The trash as the system's file manager object (`NSFileManager`) fills it: unlike asking the Finder it needs no
/// permission to control another program.
pub(super) struct FileManagerTrash;

impl Trash for FileManagerTrash {
    fn trash(&self, paths: &[PathBuf]) -> Vec<OpError> {
        let mut context = TrashContext::new();
        context.set_delete_method(DeleteMethod::NsFileManager);
        delete(&context, paths)
    }

    fn restore(&self, originals: &[PathBuf]) -> Vec<OpError> {
        originals.iter().map(|path| OpError::new(path.clone(), crate::common::unsupported())).collect()
    }
}
