//! Previews of the focused item: the preview pane right of the list (Alt+P, [`pane`]) and quick look (Space,
//! [`quick_look`]), both showing images, text, JSON, Markdown, source code, tables, folder and archive contents and hex
//! dumps (documents with a system thumbnail show that). Quick look (and the pane with the setting
//! `pane_system_previews`) leaves other types with a system preview handler (Windows, macOS: PDF, Office, mail) to it,
//! shown in a native window ([`native`]). Files are read by one worker per preview that always takes the newest
//! request, so moving quickly through a list never queues up reads; everything is decoded and styled there.

mod doc;
mod format;
mod formats;
mod highlight;
mod image_view;
mod load;
mod loaded;
mod model;
mod native;
mod pane;
mod quick_look;
mod render;
mod scroll;

pub(crate) use pane::PreviewPane;
pub(crate) use quick_look::{QuickLook, QuickLookEvent};
