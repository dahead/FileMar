//! What the system adds to filemar's own title bar ([`crate::Platform::attach_chrome`]). The app draws the caption
//! buttons itself; on Windows 11 the platform also tells the system where the maximize button is, so hovering it
//! opens the snap layouts. Clicks on that button then reach the platform, not the app: it maximizes / restores the
//! window itself and reports hover and press state for drawing.

use std::sync::Arc;

/// Called (on any thread) when the app should draw the window again.
pub type Repaint = Arc<dyn Fn() + Send + Sync>;

/// Pointer state of the maximize button as the system sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonState {
    pub hovered: bool,
    pub pressed: bool,
}

pub trait WindowChrome {
    /// Where the maximize button is, in client physical pixels `[left, top, right, bottom]`; `None` when there is
    /// none (full screen).
    fn set_maximize_button(&self, rect: Option<[i32; 4]>);
    fn maximize_button(&self) -> ButtonState;
    /// Color of the thin window border the system draws (Windows 11); `None` = the system's default.
    fn set_border_color(&self, rgb: Option<[u8; 3]>);
}
