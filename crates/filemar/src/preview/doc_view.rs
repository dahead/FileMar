//! A plugin's document outside the previews: the read-only view of a file's tab (`crate::viewer`), drawn like the
//! preview's text – only the lines in view are laid out.

use super::TextView;
use crate::theme::Palette;
use filemar_plugin_host::client::DocLine;
use gpui::{AnyElement, ListAlignment, ListState, Window, px};
use std::rc::Rc;

pub struct DocView(TextView);

impl DocView {
    /// The plugin's lines as a view.
    pub fn new(lines: &[DocLine], wrap: bool) -> DocView {
        let doc = super::plugin::document(lines, wrap);
        let list = ListState::new(doc.lines.len(), ListAlignment::Top, px(400.0));
        DocView(TextView { doc: Rc::new(doc), caption: None, list })
    }

    /// The document, filling its parent and scrolling.
    pub fn element(&self, p: &'static Palette, window: &Window) -> AnyElement {
        super::render::text_view(&self.0, p, window)
    }
}
