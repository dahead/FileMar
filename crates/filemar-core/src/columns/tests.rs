//! The stored forms of the columns: a settings file and a folder's look written by the version with the `Column`
//! enum read and write back to the same bytes, and ids of columns only a newer version describes survive both.

use super::ColumnId;
use crate::folder_view::ClassicLook;
use crate::settings::Settings;
use crate::store::{Format, parse};

/// Settings with columns and widths in the list's defaults and in a saved look, as the version with the `Column`
/// enum wrote them.
const REFERENCE: &str = include_str!("reference.toml");
/// The classic views' section of a look, as that version wrote it.
const CLASSIC: &str = include_str!("classic.toml");

fn round_trip_settings(text: &str) -> (Settings, String) {
    let (settings, report) = parse::<Settings>(text, Format::Toml);
    assert!(report.is_clean(), "settings left out values");
    let written = toml::to_string_pretty(&settings).expect("settings serialize");
    (settings, written)
}

#[test]
fn settings_write_back_the_same_bytes() {
    let (settings, written) = round_trip_settings(REFERENCE);
    assert_eq!(written, REFERENCE);
    assert_eq!(settings.list.column_widths.get(ColumnId::SIZE), Some(80.5));
}

#[test]
fn classic_look_writes_back_the_same_bytes() {
    let look: ClassicLook = toml::from_str(CLASSIC).expect("look reads");
    let ids = ["Name", "Duration", "Size", "Checksum"].map(|id| ColumnId::intern(id).expect("interned"));
    assert_eq!(&*look.columns, &ids);
    assert_eq!(look.widths.get(ids[1]), Some(70.0));
    assert_eq!(toml::to_string_pretty(&look).expect("look serializes"), CLASSIC);
}

#[test]
fn unknown_columns_survive_settings() {
    let text = REFERENCE.replacen("    \"Tags\",\n", "    \"Tags\",\n    \"Future\",\n", 1).replacen(
        "[column_widths]\n",
        "[column_widths]\nfuture = 50.0\n",
        1,
    );
    assert_ne!(text, REFERENCE);
    let (settings, written) = round_trip_settings(&text);
    assert_eq!(written, text);
    assert_eq!(settings.list.columns.len(), 8);
    assert_eq!(settings.list.column_widths.get(ColumnId::new("Future")), Some(50.0));
}

#[test]
fn unknown_columns_survive_a_look() {
    let text = CLASSIC.replacen("    \"Size\",\n", "    \"Size\",\n    \"Later\",\n", 1).replacen(
        "duration = 70.0\n",
        "duration = 70.0\nlater = 12.0\n",
        1,
    );
    let mut look: ClassicLook = toml::from_str(&text).expect("look reads");
    assert_eq!(toml::to_string_pretty(&look).expect("look serializes"), text);
    let tags = ColumnId::new("Tags");
    look.columns.set_shown(tags, true);
    look.columns.place(tags, Some(ColumnId::NAME));
    let written = toml::to_string_pretty(&look).expect("look serializes");
    assert!(written.contains("\"Tags\",\n    \"Name\",\n    \"Duration\",\n    \"Size\",\n    \"Later\",\n"));
}

#[test]
fn widths_find_ids_by_their_lowercase_name() {
    let (settings, _) = round_trip_settings(REFERENCE);
    let mut widths = settings.list.column_widths;
    assert_eq!(widths.get(ColumnId::NAME), Some(240.0));
    widths.set(ColumnId::new("Tags"), 99.0);
    assert_eq!(widths.get(ColumnId::new("Tags")), Some(99.0));
    widths.remove(ColumnId::NAME);
    assert_eq!(widths.get(ColumnId::NAME), None);
    assert_eq!(ColumnId::intern("Name"), Some(ColumnId::NAME));
}
