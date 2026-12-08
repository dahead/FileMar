//! A catalog's header: the lines `Name: value` in the text of the entry with the empty id.

/// A header field filemar reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeaderField {
    /// The catalog's language code.
    Language,
    /// Name of the language in itself (filemar's own field).
    NativeName,
    ContentType,
    PluralForms,
    ProjectIdVersion,
}

impl HeaderField {
    const ALL: [HeaderField; 5] = [
        HeaderField::Language,
        HeaderField::NativeName,
        HeaderField::ContentType,
        HeaderField::PluralForms,
        HeaderField::ProjectIdVersion,
    ];

    /// The field's name in a `.po` file.
    pub(crate) fn name(self) -> &'static str {
        match self {
            HeaderField::Language => "Language",
            HeaderField::NativeName => "X-Native-Name",
            HeaderField::ContentType => "Content-Type",
            HeaderField::PluralForms => "Plural-Forms",
            HeaderField::ProjectIdVersion => "Project-Id-Version",
        }
    }

    /// The field a `.po` file names `name` (in any case).
    fn named(name: &str) -> Option<HeaderField> {
        HeaderField::ALL.into_iter().find(|field| field.name().eq_ignore_ascii_case(name))
    }
}

/// The name of a header line: a field filemar knows, or another one, kept as it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
enum HeaderName {
    Known(HeaderField),
    Other(String),
}

/// The header lines of a catalog, in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Header {
    lines: Vec<(HeaderName, String)>,
}

impl Header {
    /// The header in `text`, the text of the entry with the empty id (lines without a colon are dropped).
    pub(crate) fn parse(text: &str) -> Header {
        let line = |line: &str| {
            let (name, value) = line.split_once(':')?;
            let name = name.trim();
            let name = HeaderField::named(name).map_or_else(|| HeaderName::Other(name.to_owned()), HeaderName::Known);
            Some((name, value.trim().to_owned()))
        };
        Header { lines: text.lines().filter_map(line).collect() }
    }

    /// The value of `field`.
    pub(crate) fn get(&self, field: HeaderField) -> Option<&str> {
        self.lines.iter().find(|(name, _)| *name == HeaderName::Known(field)).map(|(_, value)| value.as_str())
    }

    /// Sets `field`, adding it at the end when it is missing.
    pub(crate) fn set(&mut self, field: HeaderField, value: &str) {
        match self.lines.iter_mut().find(|(name, _)| *name == HeaderName::Known(field)) {
            Some((_, v)) => value.clone_into(v),
            None => self.lines.push((HeaderName::Known(field), value.to_owned())),
        }
    }

    /// The lines as `(name, value)`, in file order.
    pub(crate) fn lines(&self) -> impl Iterator<Item = (&str, &str)> {
        self.lines.iter().map(|(name, value)| {
            let name = match name {
                HeaderName::Known(field) => field.name(),
                HeaderName::Other(name) => name,
            };
            (name, value.as_str())
        })
    }
}
