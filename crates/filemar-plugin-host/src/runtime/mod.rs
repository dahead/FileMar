//! The host process: connects to filemar, loads plugins on request and forwards calls and contributions.

mod ask;
mod ask_file;
mod canvas_events;
mod events;
mod host_api;
mod loader;
mod nodes;
mod pace;
mod provide;
mod pulse;
mod surface_events;
mod worker;

pub use loader::{Loader, Module, library_loader};

use crate::protocol::{self, FromHost, PluginKey, SharedStream, ToHost};
use filemar_platform::local_socket::Stream;
use host_api::HostShared;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use worker::{Job, Worker};

/// How long the plugins get to shut down when filemar closes the connection.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

/// Entry point of `filemar-plugin-host`; returns the exit code.
pub fn main() -> i32 {
    // The socket and the token come on standard input: a command line can be read by every user.
    let mut greeting = String::new();
    let _ = io::stdin().read_line(&mut greeting);
    let Some((socket, token)) = protocol::parse_host_greeting(&greeting) else {
        eprintln!("filemar-plugin-host is started by filemar");
        return 2;
    };
    match run(&socket, token) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("filemar-plugin-host: {e}");
            1
        }
    }
}

fn run(socket: &str, token: u64) -> io::Result<()> {
    let stream = SharedStream::new(Stream::connect(socket)?);
    let out = spawn_writer(stream.clone())?;
    let _ = out.send(FromHost::Hello { build: protocol::build_id(), token });
    // Unbuffered: a reader's buffer would keep the bytes of form values (passwords) that `serve` overwrites.
    let mut stream = stream;
    // The handshake: filemar confirms the connection before anything else.
    match protocol::read_frame::<ToHost>(&mut stream, &mut Vec::new())? {
        ToHost::Welcome => {}
        other => return Err(io::Error::other(format!("filemar did not confirm the connection ({other:?})"))),
    }
    serve(stream, out, library_loader())
}

/// Sends the host's messages on a thread of its own, so plugin threads never block on the socket. Progress updates
/// and status bar item texts are paced there ([`pace`]). A message larger than a frame is replaced ([`refused`]);
/// only a broken connection ends the thread.
pub fn spawn_writer(send: impl Write + Send + 'static) -> io::Result<Sender<FromHost>> {
    spawn_writer_within(send, protocol::MAX_FRAME)
}

/// [`spawn_writer`] with frames up to `limit` bytes.
fn spawn_writer_within(mut send: impl Write + Send + 'static, limit: u32) -> io::Result<Sender<FromHost>> {
    let (tx, rx) = channel::<FromHost>();
    std::thread::Builder::new().name("ipc writer".into()).spawn(move || {
        let (mut buf, mut pacer, mut out) = (Vec::new(), pace::Pacer::default(), Vec::new());
        loop {
            let message = match pacer.next_due() {
                None => rx.recv().ok(),
                Some(due) => match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
                    Ok(message) => Some(message),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                },
            };
            let now = Instant::now();
            pacer.due(now, &mut out);
            match message {
                Some(message) => pacer.take(message, now, &mut out),
                None if out.is_empty() && pacer.next_due().is_none() => break,
                None => {}
            }
            for message in out.drain(..) {
                let written = match protocol::write_frame_within(&mut send, &message, &mut buf, limit) {
                    Err(e) if e.kind() == io::ErrorKind::InvalidInput => {
                        refused(&message, &e.to_string()).is_none_or(|instead| {
                            protocol::write_frame_within(&mut send, &instead, &mut buf, limit).is_ok()
                        })
                    }
                    result => result.is_ok(),
                };
                if message.carries_secrets() {
                    filemar_core::secret::wipe_bytes(&mut buf);
                }
                if !written {
                    return;
                }
            }
        }
    })?;
    Ok(tx)
}

/// What goes out instead of a message too large for a frame: an empty answer to a provider call (filemar uses its
/// own), else a line in the plugin's log.
fn refused(message: &FromHost, why: &str) -> Option<FromHost> {
    match message {
        FromHost::Provided { call, .. } => Some(FromHost::Provided { call: *call, data: None }),
        FromHost::Loaded { plugin, .. } => Some(FromHost::Loaded { plugin: *plugin, result: Err(why.to_owned()) }),
        other => other.plugin().map(|plugin| {
            let text = format!("not sent to filemar: {why}");
            FromHost::Log { plugin, level: protocol::LogLevel::Error, text }
        }),
    }
}

/// Reads filemar's requests until the connection closes, then shuts the plugins down.
pub fn serve(mut input: impl Read, out: Sender<FromHost>, loader: Loader) -> io::Result<()> {
    let mut plugins: HashMap<PluginKey, Worker> = HashMap::new();
    // Plugins that are shutting down: still asked for their heartbeat.
    let mut leaving: Vec<(PluginKey, Worker)> = Vec::new();
    let shared = Arc::new(HostShared::default());
    let mut buf = Vec::new();
    let result = loop {
        let request = match protocol::read_frame::<ToHost>(&mut input, &mut buf) {
            Ok(request) if request.carries_secrets() => {
                filemar_core::secret::wipe_bytes(&mut buf);
                request
            }
            Ok(request) => request,
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break Ok(()),
            Err(e) => break Err(e),
        };
        match request {
            ToHost::Load(spec) => {
                let plugin = spec.plugin;
                if plugins.contains_key(&plugin) {
                    let result = Err("this plugin is already loaded".into());
                    let _ = out.send(FromHost::Loaded { plugin, result });
                    continue;
                }
                match Worker::spawn(spec, loader.clone(), out.clone(), shared.clone()) {
                    Ok(worker) => drop(plugins.insert(plugin, worker)),
                    Err(e) => drop(out.send(FromHost::Loaded { plugin, result: Err(e.to_string()) })),
                }
            }
            ToHost::Invoke { call, plugin, invocation } => match plugins.get(&plugin) {
                Some(worker) => worker.send(Job::Invoke(call, invocation)),
                None => drop(out.send(FromHost::Done { call, ok: false })),
            },
            ToHost::Event { call, plugin, event } => match plugins.get(&plugin) {
                Some(worker) => {
                    // Known at once, not when the plugin's thread gets to the event: that thread may be the one
                    // waiting for filemar on behalf of the job.
                    if let protocol::Event::JobCancelled(job) = &event {
                        shared.cancel_job(*job);
                    }
                    worker.send(Job::Event(call, event));
                }
                None => drop(out.send(FromHost::Done { call, ok: false })),
            },
            ToHost::Provide { call, plugin, request } => match plugins.get(&plugin) {
                Some(worker) => worker.send(Job::Provide(call, request)),
                None => drop(out.send(FromHost::Provided { call, data: None })),
            },
            ToHost::Ask { call, plugin, ask } => match plugins.get(&plugin) {
                Some(worker) => worker.send(Job::Ask(call, ask)),
                None => drop(out.send(FromHost::Asked { call, taken: false })),
            },
            ToHost::AskFile { call, plugin, ask } => match plugins.get(&plugin) {
                Some(worker) => worker.send(Job::AskFile(call, ask)),
                None => drop(out.send(FromHost::Asked { call, taken: false })),
            },
            ToHost::Reply { query, reply } => shared.reply(query, reply),
            ToHost::Unload { plugin } => match plugins.remove(&plugin) {
                Some(worker) => {
                    worker.send(Job::Unload);
                    leaving.push((plugin, worker));
                }
                None => drop(out.send(FromHost::Unloaded { plugin })),
            },
            ToHost::Ping { seq } => {
                leaving.retain(|(_, worker)| !worker.is_finished());
                let all = plugins.iter().map(|(&key, worker)| (key, worker));
                let all = all.chain(leaving.iter().map(|(key, worker)| (*key, worker)));
                let silent = all.filter_map(|(key, worker)| Some((key, worker.asked())).filter(|&(_, n)| n > 0));
                let _ = out.send(FromHost::Pong { seq, silent: silent.collect() });
            }
            ToHost::Welcome => {}
            ToHost::Exit => break Ok(()),
        }
    };
    for worker in plugins.values() {
        worker.send(Job::Unload);
    }
    let deadline = Instant::now() + SHUTDOWN_GRACE;
    let finished = || plugins.values().chain(leaving.iter().map(|(_, worker)| worker)).all(Worker::is_finished);
    while Instant::now() < deadline && !finished() {
        std::thread::sleep(Duration::from_millis(10));
    }
    result
}

#[cfg(test)]
mod api05_tests;
#[cfg(test)]
mod api_tests;
#[cfg(test)]
mod canvas_tests;
#[cfg(test)]
mod file_tests;
#[cfg(test)]
mod form_tests;
#[cfg(test)]
mod job_tests;
#[cfg(test)]
mod level_tests;
#[cfg(test)]
mod node_ops_tests;
#[cfg(test)]
mod node_tests;
#[cfg(test)]
mod places_tests;
#[cfg(test)]
mod recut_tests;
#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;
#[cfg(test)]
mod viewer_tests;
