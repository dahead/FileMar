//! The test fixture of plugin API 0.9, driven by filemar's self-test (group `plugins`, `bench/checks/plugins_vfs.rs`).
//! It grows with each sub-phase of phase 26; never shipped.
//!
//! 26.1 ([`form`]): the command `form` shows a form with every kind of field; its answer is written to
//! `form-answer.txt` in the plugin's storage folder (the button, then one `id=value` line per field) for the
//! self-test to read. The field "Server" is required and checked live: a name with "bad" in it is refused. The
//! form stays open after OK: a server with "refused" in its name fails after "Connecting …", any other closes it.
//! The command `secret` stores, reads and removes a secret ([`secrets`]).
//!
//! 26.2 – 26.4 ([`fs`], [`stream`]): the root `memfs://`, an in-memory hierarchy of files and folders (the SDK's
//! file set): late batches, a message, a duplicate id, 100,000 nodes, ids no path could hold, typed addresses,
//! nodes changed in place, descriptions (also later, also none), profiles per container and one registered again,
//! nodes that lie deeper than their container, progress of a job, a preselection, reading what a path names; and
//! what nodes hold: one node as it is now, reads and writes in chunks, a node type that cannot seek, a read
//! answered later and cancelled, and `Host::read` for real files and nodes.
//!
//! 26.5 ([`db`]): the root `memdb://`, whose nodes are no files: node types and fields of the plugin's own, with
//! numbers, sizes and times as values. [`files`]: requests about real files – a provider of every kind for
//! `.vfsdoc` files, each request answered by its own function.
//!
//! 26.6 ([`recut`]): the calls that took the place of the structs with several purposes – jobs for the plugin's
//! own work and a file operation, the parts of a folder's data, the ways of selecting, tab and list calls, a list
//! read as nodes, a context menu entry for nodes and a navigation pane section that shows a node's children.
//!
//! 26.7 ([`look`]): the root `memlook://` – an icon with several images, a node type with an overlay, children
//! that differ by where they are shown, and providers asked about nodes with contents, whose preview is a
//! document with a picture.
//!
//! 26.8 ([`ops`]): the root `memops://`, whose nodes the user activates, searches, renames, deletes, creates,
//! copies and moves – each operation done by the plugin, which tells filemar what changed.
//!
//! 26.9 ([`xfer`]): the root `memxfer://`, which takes copies of real files and of other roots' nodes and gives
//! its own out, with their times, continued where a copy ended early.
//!
//! 26.11 ([`ui`]): the root `memui://`, whose profile decides filemar's commands, menus, buttons and status bar
//! items around it.
//!
//! 26.12 ([`surface`]): the root `memsurf://` and the plugin's surfaces – a view of nodes and one of controls with
//! an editor and a button, a tree in the navigation pane and a page of the preview pane.
//!
//! 26.13 ([`canvas`]): the root `memcanvas://` with a canvas view the plugin draws – a small scene of blocks with
//! hit areas that are nodes and a real folder, answering the user's input with new lists, a moved transform and
//! an animation – and a canvas page of the preview pane around real folders.

mod canvas;
mod db;
mod files;
mod form;
mod fs;
mod look;
mod ops;
mod recut;
mod secrets;
mod stream;
mod surface;
mod ui;
mod xfer;

use filemar_plugin_api::{
    ActivateRequest, CreateRequest, DeleteRequest, RenameRequest, SearchRequest, TransferRequest,
};
use filemar_plugin_api::{
    Address, Answer, Bytes, Children, ChildrenRequest, Command, DescribeRequest, Description, Event, Host, IconRequest,
    Image, Invocation, Node, Plugin, Preview, PreviewRequest, PropertiesRequest, ReadRequest, ResolveRequest,
    SaveRequest, StatRequest, TabContent, ThumbnailRequest, ViewerRequest, WriteRequest,
};

pub struct Vfs {
    host: Host,
    work: form::Work,
}

impl Plugin for Vfs {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_command(&Command { id: "form", title: "VFS form", ..Command::default() }).map_err(e)?;
        host.register_command(&Command { id: "secret", title: "VFS secret", ..Command::default() }).map_err(e)?;
        fs::register(&host).map_err(e)?;
        stream::register(&host).map_err(e)?;
        db::register(&host).map_err(e)?;
        files::register(&host).map_err(e)?;
        recut::register(&host).map_err(e)?;
        look::register(&host).map_err(e)?;
        ops::register(&host).map_err(e)?;
        xfer::register(&host).map_err(e)?;
        ui::register(&host).map_err(e)?;
        surface::register(&host).map_err(e)?;
        canvas::register(&host).map_err(e)?;
        Ok(Vfs { host, work: form::Work::default() })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "form" => form::show(&self.host),
            "secret" => {
                secrets::run(&self.host, &mut self.work);
                Ok(())
            }
            _ if fs::invoke(&self.host, invocation)
                || recut::invoke(&self.host, invocation)
                || ops::invoke(&self.host, invocation)
                || ui::invoke(&self.host, invocation) =>
            {
                Ok(())
            }
            other => Err(format!("unknown command {other}")),
        }
    }

    fn event(&mut self, event: &Event<'_>) {
        match event {
            Event::Dialog { id, button, values, .. } => {
                form::answered(&self.host, *id, *button, values, &mut self.work);
            }
            Event::DialogChanged { id, field, value } => form::changed(&self.host, *id, field, value),
            other
                if recut::event(&self.host, other)
                    || ops::event(&self.host, other)
                    || canvas::event(&self.host, other)
                    || surface::event(&self.host, other) => {}
            other => fs::event(&self.host, other),
        }
    }

    fn children(&mut self, request: &ChildrenRequest) -> Answer<Children> {
        match request.node.root.as_str() {
            db::ROOT => db::children(request),
            look::ROOT => look::children(request),
            ops::ROOT => ops::children(request),
            xfer::ROOT => xfer::children(request),
            ui::ROOT => ui::children(request),
            surface::ROOT => surface::children(request),
            canvas::ROOT => canvas::children(request),
            _ => fs::children(&self.host, request),
        }
    }

    fn describe(&mut self, request: &DescribeRequest) -> Answer<Description> {
        match request.node.root.as_str() {
            db::ROOT => db::describe(request),
            ops::ROOT | xfer::ROOT | ui::ROOT => Answer::Now(Description::default()),
            surface::ROOT => surface::describe(request),
            canvas::ROOT => canvas::describe(request),
            _ => fs::describe(&self.host, request),
        }
    }

    fn resolve(&mut self, request: &ResolveRequest<'_>) -> Answer<Address> {
        match request.base.root.as_str() {
            fs::ROOT => fs::resolve(request),
            ops::ROOT => ops::resolve(request),
            surface::ROOT => surface::resolve(request),
            _ => Answer::Refused,
        }
    }

    fn stat(&mut self, request: &StatRequest) -> Answer<Node> {
        match request.node.root.as_str() {
            look::ROOT => look::stat(request),
            ops::ROOT => ops::stat(request),
            xfer::ROOT => xfer::stat(request),
            canvas::ROOT => canvas::stat(request),
            _ => stream::stat(&self.host, request),
        }
    }

    fn read(&mut self, request: &ReadRequest) -> Answer<Bytes> {
        match request.node.root.as_str() {
            look::ROOT => look::read(request),
            xfer::ROOT => xfer::read(request),
            _ => stream::read(&self.host, request),
        }
    }

    fn write(&mut self, request: &WriteRequest<'_>) -> Answer<()> {
        match request.node.root.as_str() {
            look::ROOT => look::write(request),
            xfer::ROOT => xfer::write(&self.host, request),
            _ => stream::write(&self.host, request),
        }
    }

    fn activate(&mut self, request: &ActivateRequest) -> Answer<()> {
        ops::activate(&self.host, request)
    }

    fn search(&mut self, request: &SearchRequest<'_>) -> Answer<Vec<Node>> {
        ops::search(&self.host, request)
    }

    fn rename(&mut self, request: &RenameRequest<'_>) -> Answer<Address> {
        ops::rename(&self.host, request)
    }

    fn delete(&mut self, request: &DeleteRequest) -> Answer<()> {
        match request.nodes.first().is_some_and(|n| n.root == xfer::ROOT) {
            true => xfer::delete(&self.host, request),
            false => ops::delete(&self.host, request),
        }
    }

    fn create(&mut self, request: &CreateRequest<'_>) -> Answer<Address> {
        match request.container.root.as_str() {
            xfer::ROOT => xfer::create(&self.host, request),
            _ => ops::create(&self.host, request),
        }
    }

    fn transfer(&mut self, request: &TransferRequest) -> Answer<()> {
        ops::transfer(&self.host, request)
    }

    fn icon(&mut self, request: &IconRequest<'_>) -> Answer<Image> {
        files::icon(request)
    }

    fn thumbnail(&mut self, request: &ThumbnailRequest<'_>) -> Answer<Image> {
        files::thumbnail(&self.host, request)
    }

    fn preview(&mut self, request: &PreviewRequest<'_>) -> Answer<Preview> {
        match look::provides(request.provider) {
            true => look::preview(&self.host, request),
            false => files::preview(request),
        }
    }

    fn properties(&mut self, request: &PropertiesRequest<'_>) -> Answer<Vec<(String, String)>> {
        match look::provides(request.provider) {
            true => look::properties(&self.host, request),
            false => files::properties(request),
        }
    }

    fn viewer(&mut self, request: &ViewerRequest<'_>) -> Answer<TabContent> {
        files::viewer(request)
    }

    fn save(&mut self, request: &SaveRequest<'_>) -> Answer<()> {
        files::save(request)
    }
}

filemar_plugin_api::export_plugin!(Vfs);
