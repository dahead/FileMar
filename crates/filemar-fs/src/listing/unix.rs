//! Unix ownership and permissions of an item: the permission bits as a [`UnixMode`] read by class ([`Who`]) and
//! right ([`Right`]), and the owning user or group as an [`Owner`], by name or by number.

use std::fmt;

/// Whom a set of permission bits is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Owner,
    Group,
    Others,
}

impl Who {
    pub const ALL: [Who; 3] = [Who::Owner, Who::Group, Who::Others];

    /// How far this class's three bits are shifted in the mode.
    const fn shift(self) -> u32 {
        match self {
            Who::Owner => 6,
            Who::Group => 3,
            Who::Others => 0,
        }
    }
}

/// One permission a class can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Right {
    Read,
    Write,
    Execute,
}

impl Right {
    pub const ALL: [Right; 3] = [Right::Read, Right::Write, Right::Execute];

    const fn bit(self) -> u32 {
        match self {
            Right::Read => 4,
            Right::Write => 2,
            Right::Execute => 1,
        }
    }

    /// The letter `ls -l` shows for the right.
    const fn letter(self) -> char {
        match self {
            Right::Read => 'r',
            Right::Write => 'w',
            Right::Execute => 'x',
        }
    }
}

/// The permission bits of an item: read, write and execute for owner, group and others, plus set-user-id,
/// set-group-id and sticky, which are kept as they are when a right is changed. Displayed as `rwxr-xr-x`; `{:o}`
/// gives the octal form (`755`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UnixMode(u16);

impl UnixMode {
    const MASK: u32 = 0o7777;

    /// The permission part of a raw `st_mode` (file type bits are dropped).
    pub const fn from_bits(bits: u32) -> UnixMode {
        UnixMode((bits & Self::MASK) as u16)
    }

    /// The mode with exactly the rights `has` answers yes for.
    pub fn from_rights(has: impl Fn(Who, Right) -> bool) -> UnixMode {
        Who::ALL.into_iter().fold(UnixMode::default(), |mode, who| {
            Right::ALL.into_iter().fold(mode, |mode, right| mode.with(who, right, has(who, right)))
        })
    }

    /// The raw bits (`0o7777` at most), for the system and protocol calls that take them.
    pub const fn bits(self) -> u32 {
        self.0 as u32
    }

    const fn mask(who: Who, right: Right) -> u16 {
        (right.bit() << who.shift()) as u16
    }

    pub const fn has(self, who: Who, right: Right) -> bool {
        self.0 & Self::mask(who, right) != 0
    }

    /// The mode with `right` of `who` set to `on`.
    #[must_use]
    pub const fn with(self, who: Who, right: Right, on: bool) -> UnixMode {
        let mask = Self::mask(who, right);
        UnixMode(if on { self.0 | mask } else { self.0 & !mask })
    }

    /// The mode with `right` of `who` flipped.
    #[must_use]
    pub const fn toggled(self, who: Who, right: Right) -> UnixMode {
        UnixMode(self.0 ^ Self::mask(who, right))
    }
}

impl fmt::Display for UnixMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use fmt::Write as _;
        for who in Who::ALL {
            for right in Right::ALL {
                f.write_char(if self.has(who, right) { right.letter() } else { '-' })?;
            }
        }
        Ok(())
    }
}

impl fmt::Octal for UnixMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Octal::fmt(&self.0, f)
    }
}

/// The user or group owning an item: by name where the system or server knows one, else by number.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Name(String),
    Id(u32),
}

impl Owner {
    /// The name if there is one, else the number.
    pub fn named_or(name: Option<String>, id: Option<u32>) -> Option<Owner> {
        name.map(Owner::Name).or(id.map(Owner::Id))
    }
}

impl fmt::Display for Owner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Owner::Name(name) => f.write_str(name),
            Owner::Id(id) => write!(f, "{id}"),
        }
    }
}
