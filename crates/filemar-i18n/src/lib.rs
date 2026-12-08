//! filemar's translation runtime. The source names every UI text by a short message id (`area.name`, e.g.
//! `cmd.copy_path`); the texts themselves, US English included, live in the gettext catalogs of this crate, which
//! its build script checks and builds in. [`t`] returns the text of an id in the current language,
//! [`tf!`] fills the `{}` placeholders of a text, [`tn!`] picks the plural form for a count, [`tr_mark!`] marks an id
//! in a table that is translated later with `t(id)`. A [`Choice`] is a type whose values are offered for choosing,
//! each named by a message id.
//!
//! The crate's binary (`cargo run -p filemar-i18n -- update | check | status | new`) extracts the ids from the
//! source and keeps the catalogs in step; its catalog model and extractor are not part of this library.

mod choice;
mod number;
mod plural;
mod runtime;

pub use choice::Choice;
pub use number::NumberMarks;
pub use plural::{PluralRule, PluralRuleError};
pub use runtime::{Language, LanguageChoice, fill, language, set_language, t, tn};
