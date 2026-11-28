//! The jobs view: a tab (path `::Jobs`) that lists every file operation of the process instead of a folder –
//! running and waiting ones in queue order, then finished ones (still in the operation list, then the records of
//! `ops::history`), each with its icon, id, title, state and the buttons that fit it. A bar on top acts on all of
//! them. Keyboard: Up / Down select, Space pauses / resumes (holds a waiting one), Delete cancels, Enter starts a
//! waiting one now, Alt+Up / Alt+Down move a waiting one.

mod row;
mod view;

pub(crate) use view::JobsView;
