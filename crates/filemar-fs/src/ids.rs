//! Ids. A [`Uid`] is unique within and across runs (ids kept in files or sent between processes, written as 32
//! lowercase hex digits); a [`Serial`] is a number unique within the process, never 0 (ids that live only while the
//! app runs). Every kind of id is a type of its own over one of them ([`uid_type!`](crate::uid_type),
//! [`serial_type!`](crate::serial_type)), so the id of one thing cannot be passed where another's is meant;
//! [`new_id`] and [`next_number`] make the caller's type. No external crate needed.

use std::fmt;
use std::num::NonZeroU64;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

// Counted here only; process-wide so every id of the process is unique.
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// 128 bits unique within and across runs (time, process id, counter), spread so ids do not look sequential.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Uid(u128);

impl Uid {
    fn generate() -> Uid {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let a = mix(nanos ^ u64::from(std::process::id()).rotate_left(32));
        let b = mix(count.wrapping_add(nanos.rotate_left(17)));
        Uid((u128::from(a) << 64) | u128::from(b))
    }
}

/// A new id of the caller's type, unique within and across runs.
pub fn new_id<T: From<Uid>>() -> T {
    T::from(Uid::generate())
}

impl fmt::Display for Uid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

impl fmt::Debug for Uid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Text that is no id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAnId;

impl fmt::Display for NotAnId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not an id")
    }
}

impl std::error::Error for NotAnId {}

impl FromStr for Uid {
    type Err = NotAnId;

    /// Exactly 32 hex digits.
    fn from_str(text: &str) -> Result<Uid, NotAnId> {
        if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(NotAnId);
        }
        u128::from_str_radix(text, 16).map(Uid).map_err(|_| NotAnId)
    }
}

impl serde::Serialize for Uid {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Uid {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Uid, D::Error> {
        let text = std::borrow::Cow::<str>::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// A number unique within the process, never 0. Its text form is the decimal number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Serial(NonZeroU64);

impl Serial {
    /// The number (to mix into a hash or a UI element's id).
    pub fn get(self) -> u64 {
        self.0.get()
    }
}

/// A new id of the caller's type, unique within the process. It shares [`new_id`]'s counter, which takes each count
/// once either way.
pub fn next_number<T: From<Serial>>() -> T {
    let count = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    T::from(Serial(NonZeroU64::new(count).unwrap_or(NonZeroU64::MIN)))
}

impl fmt::Display for Serial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for Serial {
    type Err = NotAnId;

    fn from_str(text: &str) -> Result<Serial, NotAnId> {
        text.parse().map(Serial).map_err(|_| NotAnId)
    }
}

/// Written as its number, for messages between processes (never to a file: the next run counts anew).
impl serde::Serialize for Serial {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(self.get())
    }
}

impl<'de> serde::Deserialize<'de> for Serial {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Serial, D::Error> {
        let number = NonZeroU64::deserialize(deserializer)?;
        Ok(Serial(number))
    }
}

/// A process id of the system: names other filemar processes (peers, the process a restart replaces) and the files
/// that belong to one process. Written as its decimal number (also in messages between processes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Pid(u32);

impl Pid {
    /// This process.
    pub fn current() -> Pid {
        Pid(std::process::id())
    }

    /// The system's number for the process (for the system calls that look at it).
    pub fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Pid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for Pid {
    type Err = NotAnId;

    fn from_str(text: &str) -> Result<Pid, NotAnId> {
        text.parse().map(Pid).map_err(|_| NotAnId)
    }
}

/// SplitMix64 finalizer: spreads the bits so ids do not look sequential.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Defines an id type over a [`Uid`]: copied freely, written as its 32 hex digits (serde and `Display`), read back
/// with `FromStr`, made by `new()`. The defining crate needs `serde` with `derive`.
#[macro_export]
macro_rules! uid_type {
    ($(#[$doc:meta])* $vis:vis $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        $vis struct $name($crate::ids::Uid);

        impl $name {
            /// A new id, unique within and across runs.
            #[allow(clippy::new_without_default, reason = "an id is never made by default")]
            pub fn new() -> Self {
                $crate::ids::new_id()
            }
        }

        impl From<$crate::ids::Uid> for $name {
            fn from(uid: $crate::ids::Uid) -> Self {
                Self(uid)
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Display::fmt(&self.0, f)
            }
        }

        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::ids::NotAnId;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                text.parse().map(Self)
            }
        }
    };
}

/// Defines an id type over a [`Serial`]: copied freely, made by `new()`, never written to a file (`Display` and
/// `FromStr` are the decimal number, for texts that live only while the app runs).
#[macro_export]
macro_rules! serial_type {
    ($(#[$doc:meta])* $vis:vis $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis struct $name($crate::ids::Serial);

        impl $name {
            /// A new id, unique within the process.
            #[allow(clippy::new_without_default, reason = "an id is never made by default")]
            pub fn new() -> Self {
                $crate::ids::next_number()
            }

            /// The number (to mix into a hash or a UI element's id).
            pub fn get(self) -> u64 {
                self.0.get()
            }
        }

        impl From<$crate::ids::Serial> for $name {
            fn from(serial: $crate::ids::Serial) -> Self {
                Self(serial)
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                ::std::fmt::Display::fmt(&self.0, f)
            }
        }

        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::ids::NotAnId;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                text.parse().map(Self)
            }
        }
    };
}
