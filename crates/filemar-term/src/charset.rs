//! The character sets a program designates and shifts between: ASCII or DEC's line drawing set in the slots G0 and
//! G1, one of which is active.

/// One of the two slots a character set is designated to (`ESC (` for G0, `ESC )` for G1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Slot {
    #[default]
    G0,
    G1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Charset {
    #[default]
    Ascii,
    /// DEC special graphics (line drawing).
    DecGraphics,
}

impl Charset {
    /// The set the final byte of a designation names: `0` is the line drawing set, anything else is taken as ASCII.
    pub(crate) fn from_final(byte: u8) -> Charset {
        if byte == b'0' { Charset::DecGraphics } else { Charset::Ascii }
    }

    /// The character `c` stands for in this set.
    pub(crate) fn map(self, c: char) -> char {
        match self {
            Charset::Ascii => c,
            Charset::DecGraphics => dec_graphics(c),
        }
    }
}

/// The sets in both slots and the slot printing uses (SI selects G0, SO selects G1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Charsets {
    g0: Charset,
    g1: Charset,
    active: Slot,
}

impl Charsets {
    pub(crate) fn designate(&mut self, slot: Slot, charset: Charset) {
        match slot {
            Slot::G0 => self.g0 = charset,
            Slot::G1 => self.g1 = charset,
        }
    }

    pub(crate) fn shift(&mut self, slot: Slot) {
        self.active = slot;
    }

    /// The character `c` stands for in the active set.
    pub(crate) fn map(self, c: char) -> char {
        match self.active {
            Slot::G0 => self.g0.map(c),
            Slot::G1 => self.g1.map(c),
        }
    }
}

fn dec_graphics(c: char) -> char {
    match c {
        '`' => '◆',
        'a' => '▒',
        'f' => '°',
        'g' => '±',
        'j' => '┘',
        'k' => '┐',
        'l' => '┌',
        'm' => '└',
        'n' => '┼',
        'o' => '⎺',
        'p' => '⎻',
        'q' => '─',
        'r' => '⎼',
        's' => '⎽',
        't' => '├',
        'u' => '┤',
        'v' => '┴',
        'w' => '┬',
        'x' => '│',
        'y' => '≤',
        'z' => '≥',
        '{' => 'π',
        '|' => '≠',
        '}' => '£',
        '~' => '·',
        _ => c,
    }
}
