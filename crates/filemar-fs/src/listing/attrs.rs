//! What an item is ([`ItemKind`]) and the attribute flags it carries ([`Attrs`], [`CloudState`]), and how a listing
//! keeps both, with its own removed mark, in one word per item ([`ItemBits`]).

/// What an item is. A link says whether its target is a folder (a broken link leads to none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ItemKind {
    #[default]
    File,
    Folder,
    /// A symbolic link or junction.
    Link {
        to_folder: bool,
    },
}

impl ItemKind {
    /// A link to an item of kind `target` (a link to a link leads where that one leads).
    pub fn link_to(target: ItemKind) -> ItemKind {
        ItemKind::Link { to_folder: target.is_folder() }
    }

    /// A folder or a link to one: it opens by going into it.
    pub fn is_folder(self) -> bool {
        match self {
            ItemKind::Folder | ItemKind::Link { to_folder: true } => true,
            ItemKind::File | ItemKind::Link { to_folder: false } => false,
        }
    }

    pub fn is_link(self) -> bool {
        match self {
            ItemKind::Link { .. } => true,
            ItemKind::File | ItemKind::Folder => false,
        }
    }

    fn bits(self) -> u32 {
        match self {
            ItemKind::File => 0,
            ItemKind::Folder => KIND_FOLDER,
            ItemKind::Link { to_folder: false } => KIND_LINK,
            ItemKind::Link { to_folder: true } => KIND_LINK | KIND_FOLDER,
        }
    }

    fn of_bits(bits: u32) -> ItemKind {
        match (bits & KIND_LINK != 0, bits & KIND_FOLDER != 0) {
            (false, false) => ItemKind::File,
            (false, true) => ItemKind::Folder,
            (true, to_folder) => ItemKind::Link { to_folder },
        }
    }
}

/// One attribute flag an item can carry and a list can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Attr {
    ReadOnly,
    Hidden,
    System,
    Archive,
    /// A reparse point (Windows: a link, junction, mount point or cloud placeholder; elsewhere a symbolic link). A
    /// walk enters one only where the platform says so.
    Reparse,
}

impl Attr {
    /// Every flag, in the order a list shows them.
    pub const ALL: [Attr; 5] = [Attr::ReadOnly, Attr::Hidden, Attr::System, Attr::Archive, Attr::Reparse];

    fn bit(self) -> u32 {
        match self {
            Attr::ReadOnly => READ_ONLY,
            Attr::Hidden => HIDDEN,
            Attr::System => SYSTEM,
            Attr::Archive => ARCHIVE,
            Attr::Reparse => REPARSE,
        }
    }
}

/// Where the content of a cloud file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloudState {
    /// On this device (also every file that is no cloud file).
    Local,
    /// Kept on this device for good ("Always keep on this device").
    Pinned,
    /// A placeholder whose content is downloaded when it is opened.
    RecallOnOpen,
    /// Not on the disk ("online only"): reading the content downloads it.
    OnlineOnly,
}

impl CloudState {
    /// Opening or reading the file downloads it first.
    pub fn needs_download(self) -> bool {
        match self {
            CloudState::RecallOnOpen | CloudState::OnlineOnly => true,
            CloudState::Local | CloudState::Pinned => false,
        }
    }
}

/// The attribute flags of an item, as the Windows `FILE_ATTRIBUTE_*` bits name them (the Linux and server readers
/// set the ones they know). Never the item's kind: that is its [`ItemKind`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attrs(u32);

// Windows `FILE_ATTRIBUTE_*` values.
const READ_ONLY: u32 = 0x1;
const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const ARCHIVE: u32 = 0x20;
const REPARSE: u32 = 0x400;
const OFFLINE: u32 = 0x1000;
const RECALL_ON_OPEN: u32 = 0x4_0000;
const PINNED: u32 = 0x8_0000;
const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
/// Every bit [`Attrs`] keeps.
const KNOWN: u32 =
    READ_ONLY | HIDDEN | SYSTEM | ARCHIVE | REPARSE | OFFLINE | RECALL_ON_OPEN | PINNED | RECALL_ON_DATA_ACCESS;

impl Attrs {
    pub const NONE: Attrs = Attrs(0);

    /// The flags of a Windows attribute word (`FILE_ATTRIBUTE_*`); bits filemar does not use are dropped, the
    /// directory bit too (it is the [`ItemKind`]).
    pub fn from_windows(raw: u32) -> Attrs {
        Attrs(raw & KNOWN)
    }

    /// These flags and the one the Unix rule takes from a name: a name that starts with a dot is hidden.
    pub fn with_unix_name(self, name: &[u8]) -> Attrs {
        if name.first() == Some(&b'.') { self.with(Attr::Hidden) } else { self }
    }

    pub fn with(self, attr: Attr) -> Attrs {
        Attrs(self.0 | attr.bit())
    }

    pub fn insert(&mut self, attr: Attr) {
        *self = self.with(attr);
    }

    pub fn has(self, attr: Attr) -> bool {
        self.0 & attr.bit() != 0
    }

    pub fn cloud_state(self) -> CloudState {
        if self.0 & (OFFLINE | RECALL_ON_DATA_ACCESS) != 0 {
            CloudState::OnlineOnly
        } else if self.0 & RECALL_ON_OPEN != 0 {
            CloudState::RecallOnOpen
        } else if self.0 & PINNED != 0 {
            CloudState::Pinned
        } else {
            CloudState::Local
        }
    }
}

// The kind and the removed mark take bits no attribute uses.
const KIND_FOLDER: u32 = 0x10;
const KIND_LINK: u32 = 0x4000_0000;
const REMOVED: u32 = 0x8000_0000;
const _: () = assert!(KNOWN & (KIND_FOLDER | KIND_LINK | REMOVED) == 0);

/// An item's kind, attributes and removed mark in one word, so a listing's item stays small.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ItemBits(u32);

impl ItemBits {
    pub(super) fn new(kind: ItemKind, attrs: Attrs) -> ItemBits {
        ItemBits(kind.bits() | attrs.0)
    }

    pub(super) fn kind(self) -> ItemKind {
        ItemKind::of_bits(self.0)
    }

    pub(super) fn attrs(self) -> Attrs {
        Attrs(self.0 & KNOWN)
    }

    pub(super) fn is_removed(self) -> bool {
        self.0 & REMOVED != 0
    }

    pub(super) fn mark_removed(&mut self) {
        self.0 |= REMOVED;
    }
}
