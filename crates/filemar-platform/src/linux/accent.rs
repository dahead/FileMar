//! Accent color: the desktop portal's `org.freedesktop.appearance accent-color` (GNOME 47+, KDE, portals that
//! forward it), else KDE's `kdeglobals`. One color comes back; the light / dark shades are derived from it.

use super::xdg;
use crate::AccentColors;
use zbus::zvariant::{OwnedValue, Value};

pub fn accent_colors() -> Option<AccentColors> {
    let rgb = portal().or_else(kde)?;
    Some(shades(rgb))
}

fn portal() -> Option<[u8; 3]> {
    let conn = zbus::blocking::Connection::session().ok()?;
    let call = |method: &str| {
        conn.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            method,
            &("org.freedesktop.appearance", "accent-color"),
        )
        .ok()
        .and_then(|reply| reply.body().deserialize::<OwnedValue>().ok())
    };
    // ReadOne (portal version 2) returns the value, the older Read wraps it once more.
    let value = call("ReadOne").or_else(|| call("Read"))?;
    let mut value: &Value = &value;
    while let Value::Value(inner) = value {
        value = inner;
    }
    let (r, g, b) = <(f64, f64, f64)>::try_from(value.try_clone().ok()?).ok()?;
    // Out of range means "no accent color set".
    let in_range = |c: f64| (0.0..=1.0).contains(&c);
    (in_range(r) && in_range(g) && in_range(b)).then(|| [r, g, b].map(|c| (c * 255.0).round() as u8))
}

/// `[General] AccentColor=61,174,233` in `~/.config/kdeglobals` (Plasma 5.25+).
fn kde() -> Option<[u8; 3]> {
    let text = std::fs::read_to_string(xdg::config_home().join("kdeglobals")).ok()?;
    parse_kdeglobals(&text)
}

fn parse_kdeglobals(text: &str) -> Option<[u8; 3]> {
    let mut general = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            general = line == "[General]";
        } else if general && let Some(value) = line.strip_prefix("AccentColor=") {
            let mut parts = value.split(',').map(|p| p.trim().parse::<u8>().ok());
            return Some([parts.next()??, parts.next()??, parts.next()??]);
        }
    }
    None
}

/// Shades for light and dark backgrounds: a light color is darkened for light themes, a dark one lightened for dark
/// themes, so text and selection keep their contrast.
fn shades(rgb: [u8; 3]) -> AccentColors {
    let luminance = (0.2126 * rgb[0] as f32 + 0.7152 * rgb[1] as f32 + 0.0722 * rgb[2] as f32) / 255.0;
    let mix = |to: f32, t: f32| rgb.map(|c| (c as f32 + (to - c as f32) * t).round() as u8);
    let light = if luminance > 0.45 { mix(0.0, 0.35) } else { rgb };
    let dark = if luminance < 0.45 { mix(255.0, 0.3) } else { rgb };
    AccentColors { light, dark }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kdeglobals_accent_is_read_from_general() {
        let text = "[Colors:View]\nAccentColor=1,2,3\n[General]\nColorScheme=BreezeDark\nAccentColor=61, 174, 233\n";
        assert_eq!(parse_kdeglobals(text), Some([61, 174, 233]));
    }

    #[test]
    fn kdeglobals_without_accent_gives_none() {
        assert_eq!(parse_kdeglobals("[General]\nColorScheme=Breeze\n"), None);
    }

    #[test]
    fn dark_accent_gets_lighter_for_dark_themes() {
        let shades = shades([0x1C, 0x71, 0xD8]);
        assert_eq!(shades.light, [0x1C, 0x71, 0xD8]);
        assert!(shades.dark.iter().zip([0x1C, 0x71, 0xD8]).all(|(&d, o)| d > o));
    }

    #[test]
    fn light_accent_gets_darker_for_light_themes() {
        let shades = shades([0xF6, 0xD3, 0x2D]);
        assert_eq!(shades.dark, [0xF6, 0xD3, 0x2D]);
        assert!(shades.light.iter().zip([0xF6, 0xD3, 0x2D]).all(|(&l, o)| l < o));
    }
}
