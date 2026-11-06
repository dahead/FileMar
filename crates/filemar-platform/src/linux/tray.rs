//! Tray icon through the StatusNotifierItem D-Bus protocol (`ksni`): KDE, most other desktops, and GNOME with the
//! AppIndicator extension.

use crate::{Image, TrayCallback, TrayEvent, TrayHandle, TraySpec};
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};
use std::io;

struct SniTray {
    tooltip: String,
    icon: Image,
    menu: Vec<(u32, String)>,
    on_event: TrayCallback,
}

/// ARGB32 in network byte order, as the protocol wants it.
fn argb(image: &Image) -> ksni::Icon {
    let data = image.rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
    ksni::Icon { width: image.width as i32, height: image.height as i32, data }
}

impl ksni::Tray for SniTray {
    fn id(&self) -> String {
        "filemar".into()
    }

    fn title(&self) -> String {
        "filemar".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![argb(&self.icon)]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.tooltip.clone(), ..Default::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        (self.on_event)(TrayEvent::Activate);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        self.menu
            .iter()
            .map(|(id, label)| {
                if label.is_empty() {
                    return MenuItem::Separator;
                }
                let id = *id;
                StandardItem {
                    label: label.replace('_', "__"),
                    activate: Box::new(move |tray: &mut SniTray| (tray.on_event)(TrayEvent::Menu(id))),
                    ..Default::default()
                }
                .into()
            })
            .collect()
    }
}

struct LinuxTray(Handle<SniTray>);

impl TrayHandle for LinuxTray {
    fn set_tooltip(&self, tooltip: &str) {
        let tooltip = tooltip.to_owned();
        self.0.update(move |tray| tray.tooltip = tooltip);
    }
}

impl Drop for LinuxTray {
    fn drop(&mut self) {
        self.0.shutdown().wait();
    }
}

pub fn create(spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
    let tray = SniTray { tooltip: spec.tooltip, icon: spec.icon, menu: spec.menu, on_event };
    let handle = tray.spawn().map_err(|e| io::Error::other(e.to_string()))?;
    Ok(Box::new(LinuxTray(handle)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argb_order() {
        let icon = argb(&Image { width: 1, height: 1, rgba: vec![1, 2, 3, 4] });
        assert_eq!(icon.data, [4, 1, 2, 3]);
    }
}
