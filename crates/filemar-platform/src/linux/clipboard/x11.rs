//! X11 clipboard (CLIPBOARD selection) with `x11rb`. Setting starts a thread that owns the selection and answers
//! paste requests until another client takes it over. Large transfers (INCR) are not supported – file lists are
//! far below the request size limit.

use crate::types::ClipboardFiles;
use std::io;
use std::time::{Duration, Instant};
use x11rb::CURRENT_TIME;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
    SelectionNotifyEvent, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const PASTE_TIMEOUT: Duration = Duration::from_millis(1500);

fn err(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

struct Client {
    conn: RustConnection,
    window: Window,
    clipboard: Atom,
}

impl Client {
    fn connect() -> io::Result<Client> {
        let (conn, screen) = x11rb::connect(None).map_err(err)?;
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id().map_err(err)?;
        let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        conn.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, 0, &aux).map_err(err)?;
        let mut client = Client { conn, window, clipboard: 0 };
        client.clipboard = client.atom("CLIPBOARD")?;
        Ok(client)
    }

    fn atom(&self, name: &str) -> io::Result<Atom> {
        Ok(self.conn.intern_atom(false, name.as_bytes()).map_err(err)?.reply().map_err(err)?.atom)
    }

    fn atom_name(&self, atom: Atom) -> Option<String> {
        let reply = self.conn.get_atom_name(atom).ok()?.reply().ok()?;
        String::from_utf8(reply.name).ok()
    }

    /// Asks the selection owner for `target` and waits for the answer.
    fn fetch(&self, target: Atom) -> Option<(Atom, Vec<u8>)> {
        let property = self.atom("FILEMAR_CLIPBOARD").ok()?;
        self.conn.convert_selection(self.window, self.clipboard, target, property, CURRENT_TIME).ok()?;
        self.conn.flush().ok()?;
        let start = Instant::now();
        let notify = loop {
            match self.conn.poll_for_event().ok()? {
                Some(Event::SelectionNotify(n)) if n.requestor == self.window => break n,
                Some(_) => {}
                None if start.elapsed() > PASTE_TIMEOUT => return None,
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        if notify.property == u32::from(AtomEnum::NONE) {
            return None;
        }
        let reply = self
            .conn
            .get_property(true, self.window, notify.property, AtomEnum::ANY, 0, u32::MAX / 4)
            .ok()?
            .reply()
            .ok()?;
        (reply.type_ != self.atom("INCR").ok()?).then_some((reply.type_, reply.value))
    }
}

pub(super) fn get() -> io::Result<Option<ClipboardFiles>> {
    let client = Client::connect()?;
    let targets_atom = client.atom("TARGETS")?;
    let Some((_, raw)) = client.fetch(targets_atom) else { return Ok(None) };
    let offered: Vec<String> = raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
        .filter_map(|atom| client.atom_name(atom))
        .collect();
    let mut read = |mime: &str| client.atom(mime).ok().and_then(|a| client.fetch(a)).map(|(_, data)| data);
    Ok(super::formats::decode(&offered, &mut read))
}

pub(super) fn set(formats: Vec<(&'static str, Vec<u8>)>) -> io::Result<()> {
    let client = Client::connect()?;
    let mut offers: Vec<(Atom, Vec<u8>)> = Vec::new();
    for (mime, data) in formats {
        if mime == super::formats::TEXT {
            for name in ["UTF8_STRING", "STRING", "TEXT", "text/plain"] {
                offers.push((client.atom(name)?, data.clone()));
            }
        }
        offers.push((client.atom(mime)?, data));
    }
    let targets = client.atom("TARGETS")?;
    client.conn.set_selection_owner(client.window, client.clipboard, CURRENT_TIME).map_err(err)?;
    let owner = client.conn.get_selection_owner(client.clipboard).map_err(err)?.reply().map_err(err)?.owner;
    if owner != client.window {
        return Err(io::Error::other(filemar_i18n::t("clipboard.could_not_take_over")));
    }
    std::thread::Builder::new().name("x11-clipboard".into()).spawn(move || serve(client, targets, offers))?;
    Ok(())
}

/// Answers paste requests until another client owns the clipboard.
fn serve(client: Client, targets: Atom, offers: Vec<(Atom, Vec<u8>)>) {
    let conn = &client.conn;
    let max_bytes = conn.maximum_request_bytes().saturating_sub(64);
    while let Ok(event) = conn.wait_for_event() {
        match event {
            Event::SelectionRequest(req) => {
                let property = if req.property == u32::from(AtomEnum::NONE) { req.target } else { req.property };
                let answered = if req.target == targets {
                    let mut atoms: Vec<Atom> = offers.iter().map(|(a, _)| *a).collect();
                    atoms.push(targets);
                    conn.change_property32(PropMode::REPLACE, req.requestor, property, AtomEnum::ATOM, &atoms).is_ok()
                } else if let Some((atom, data)) = offers.iter().find(|(a, d)| *a == req.target && d.len() < max_bytes)
                {
                    conn.change_property8(PropMode::REPLACE, req.requestor, property, *atom, data).is_ok()
                } else {
                    false
                };
                let notify = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: req.time,
                    requestor: req.requestor,
                    selection: req.selection,
                    target: req.target,
                    property: if answered { property } else { AtomEnum::NONE.into() },
                };
                let _ = conn.send_event(false, req.requestor, EventMask::NO_EVENT, notify);
                let _ = conn.flush();
            }
            Event::SelectionClear(_) => break,
            _ => {}
        }
    }
}
