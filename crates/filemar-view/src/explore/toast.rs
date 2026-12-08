//! A short message a view shows for a few seconds after something happened.

use crate::view_cx::ViewMut;
use std::time::Duration;

/// How long a message stays.
const SHOWN_FOR: Duration = Duration::from_secs(3);

struct Message {
    text: String,
    /// The animation clock's time it was shown at.
    since: f64,
}

/// The last message, while it is shown.
#[derive(Default)]
pub struct Toast {
    message: Option<Message>,
}

impl Toast {
    /// Shows `text`; one frame after its time takes it away again.
    pub fn show(&mut self, vcx: &mut ViewMut<'_>, text: String) {
        self.message = Some(Message { text, since: filemar_ui_base::anim::now() });
        vcx.repaint_after(SHOWN_FOR);
    }

    /// The message to paint now.
    pub fn text(&self) -> Option<&str> {
        let m = self.message.as_ref()?;
        (filemar_ui_base::anim::now() - m.since < SHOWN_FOR.as_secs_f64()).then_some(m.text.as_str())
    }
}
