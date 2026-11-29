//! What a drag is over in a view (`S`), and the press waiting for its release (`P`).

pub(in crate::list) struct DropState<S, P> {
    drop: Option<S>,
    press: Option<P>,
}

impl<S, P> Default for DropState<S, P> {
    fn default() -> Self {
        Self { drop: None, press: None }
    }
}

impl<S: Copy + PartialEq, P> DropState<S, P> {
    pub(in crate::list) fn drop(&self) -> Option<S> {
        self.drop
    }

    pub(in crate::list) fn is_drop(&self, spot: S) -> bool {
        self.drop == Some(spot)
    }

    pub(in crate::list) fn set_drop(&mut self, drop: Option<S>) {
        self.drop = drop;
    }

    /// Ends the drag's target; returns whether there was one.
    pub(in crate::list) fn take_drop(&mut self) -> bool {
        self.drop.take().is_some()
    }

    pub(in crate::list) fn pressing(&self) -> bool {
        self.press.is_some()
    }

    pub(in crate::list) fn press(&self) -> Option<&P> {
        self.press.as_ref()
    }

    pub(in crate::list) fn press_mut(&mut self) -> Option<&mut P> {
        self.press.as_mut()
    }

    pub(in crate::list) fn set_press(&mut self, press: Option<P>) {
        self.press = press;
    }

    pub(in crate::list) fn take_press(&mut self) -> Option<P> {
        self.press.take()
    }
}
