//! New folders and files: what the user can have made ([`NewEntry`]), an item with its content ([`NewItem`]) and
//! making it in a folder on this computer with the first free name ([`NewItem::create`]). Blocking: workers only.

use crate::listing::ItemKind;
use crate::path::{NameShape, unique_name};
use filemar_i18n::{t, tr_mark};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// What New makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewEntry {
    Folder,
    TextDocument,
}

impl NewEntry {
    /// The name it gets until the user writes another one.
    pub fn name(self) -> &'static str {
        t(match self {
            NewEntry::Folder => tr_mark!("common.new_folder"),
            NewEntry::TextDocument => tr_mark!("list.new_text_document_txt"),
        })
    }

    pub fn item(self) -> NewItem {
        match self {
            NewEntry::Folder => NewItem::Folder,
            NewEntry::TextDocument => NewItem::File(Vec::new()),
        }
    }
}

/// An item to create: an empty folder or a file with its content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewItem {
    Folder,
    File(Vec<u8>),
}

/// An item that could not be made: the name it was to have, and why.
#[derive(Debug)]
pub struct NotCreated {
    pub name: String,
    pub error: io::Error,
}

impl NewItem {
    /// The shape of the item's name: a file's extension stays when a free name is made.
    pub fn name_shape(&self) -> NameShape {
        match self {
            NewItem::Folder => NameShape::Whole,
            NewItem::File(_) => NameShape::File,
        }
    }

    pub fn kind(&self) -> ItemKind {
        match self {
            NewItem::Folder => ItemKind::Folder,
            NewItem::File(_) => ItemKind::File,
        }
    }

    /// Creates the item named `name`, or the first free variant ("name (2)"), in `folder`; returns its path.
    pub fn create(&self, folder: &Path, name: &str) -> Result<PathBuf, NotCreated> {
        let path = unique_name(folder, name, self.name_shape(), None);
        let made = match self {
            NewItem::Folder => std::fs::create_dir(&path),
            NewItem::File(content) => std::fs::File::create_new(&path).and_then(|mut file| file.write_all(content)),
        };
        match made {
            Ok(()) => Ok(path),
            Err(error) => {
                Err(NotCreated { name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(), error })
            }
        }
    }
}
