//! What reaching for a drink does ([`Draught`]).

/// What the user did with a vessel they reached for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draught {
    /// They drank from it.
    Sip,
    /// It was empty and is filled again.
    Filling,
}
