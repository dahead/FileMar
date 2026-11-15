//! The events of API 0.9's surfaces, each as its struct: where a surface shows, its controls' changes and buttons,
//! the selection of its nodes, and a canvas's events. Only plugins of 0.9 register surfaces, so no other version
//! gets them.

use crate::protocol::Event;
use filemar_plugin_api::abi::{
    self, FmStr, FmStrList, FmSurfaceButtonEvent, FmSurfaceChangedEvent, FmSurfaceHiddenEvent, FmSurfaceSelectionEvent,
    FmSurfaceShownEvent,
};
use std::ffi::c_void;

/// Hands a surface's event to `send` as its kind and struct; `None` when `event` is none of a surface.
pub(super) fn deliver(event: &Event, send: &dyn Fn(u32, *const c_void) -> bool) -> Option<bool> {
    macro_rules! hand {
        ($kind:expr, $raw:expr) => {{
            let raw = $raw;
            send($kind, (&raw const raw).cast())
        }};
    }
    Some(match event {
        Event::SurfaceShown { surface, window, folder } => hand!(
            abi::EVENT_SURFACE_SHOWN,
            FmSurfaceShownEvent {
                size: size_of::<FmSurfaceShownEvent>(),
                surface: FmStr::new(surface),
                window: FmStr::new(window),
                folder: FmStr::new(folder),
            }
        ),
        Event::SurfaceHidden { surface } => hand!(
            abi::EVENT_SURFACE_HIDDEN,
            FmSurfaceHiddenEvent { size: size_of::<FmSurfaceHiddenEvent>(), surface: FmStr::new(surface) }
        ),
        Event::SurfaceChanged { surface, window, control, value } => hand!(
            abi::EVENT_SURFACE_CHANGED,
            FmSurfaceChangedEvent {
                size: size_of::<FmSurfaceChangedEvent>(),
                surface: FmStr::new(surface),
                window: FmStr::new(window),
                control: FmStr::new(control),
                value: FmStr::new(value),
            }
        ),
        Event::SurfaceButton { surface, window, button, values } => {
            let ids: Vec<FmStr> = values.iter().map(|(control, _)| FmStr::new(control)).collect();
            let values: Vec<FmStr> = values.iter().map(|(_, value)| FmStr::new(value)).collect();
            hand!(
                abi::EVENT_SURFACE_BUTTON,
                FmSurfaceButtonEvent {
                    size: size_of::<FmSurfaceButtonEvent>(),
                    surface: FmStr::new(surface),
                    window: FmStr::new(window),
                    button: FmStr::new(button),
                    ids: FmStrList::new(&ids),
                    values: FmStrList::new(&values),
                }
            )
        }
        Event::SurfaceSelection { surface, window, paths, focused } => {
            let paths: Vec<FmStr> = paths.iter().map(|p| FmStr::new(p)).collect();
            hand!(
                abi::EVENT_SURFACE_SELECTION,
                FmSurfaceSelectionEvent {
                    size: size_of::<FmSurfaceSelectionEvent>(),
                    surface: FmStr::new(surface),
                    window: FmStr::new(window),
                    paths: FmStrList::new(&paths),
                    focused: FmStr::new(focused),
                }
            )
        }
        Event::Canvas(canvas) => return Some(super::canvas_events::deliver(canvas, send)),
        _ => return None,
    })
}
