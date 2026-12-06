//! The connections: one per server, handed out to every tab and job ([`RemoteHub`]), connected again when lost and
//! closed when nobody used them for [`IDLE`]. A connect without the user ([`RemoteHub::connect`]) uses the keys and
//! a password given earlier in this session; [`Hub::login`] is the connect of the "Connect to server" dialog. The
//! app builds the hub once at its start ([`install`]), with its SSH agent, its change listener and its log.

use crate::agent::AgentSocket;
use crate::common::Env;
use crate::login::{Login, Secret};
use crate::{ftp, sftp};
use filemar_fs::server::{ConnectError, Protocol, RemoteFs, RemoteHub, Server, ServerPath};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// A connection nobody used for this long is closed (connected again on the next use).
const IDLE: Duration = Duration::from_secs(5 * 60);
const REAP_EVERY: Duration = Duration::from_secs(30);

/// The connections of this process: process-wide because every tab, job and transfer shares one connection per
/// server. Built by [`install`] at the start.
static HUB: OnceLock<Hub> = OnceLock::new();

/// What the hub is built with ([`install`]).
pub struct HubConfig {
    /// Where the SSH files are.
    pub env: Env,
    /// Where the user's SSH agent is; `None`: logins go without the agent.
    pub agent: Option<Arc<dyn AgentSocket>>,
    /// Called (from any thread) whenever a connection comes or goes.
    pub on_change: Option<Box<dyn Fn() + Send + Sync>>,
    /// Where the hub's diagnostics go (the app's log).
    pub log: Box<dyn Fn(&str) + Send + Sync>,
}

impl HubConfig {
    /// A hub without agent and listener that logs to the console.
    fn bare() -> HubConfig {
        HubConfig { env: Env::system(), agent: None, on_change: None, log: Box::new(|text| eprintln!("{text}")) }
    }
}

/// Builds the hub of the process and starts its reaper; called once at the start, before any connect (a later
/// call changes nothing).
pub fn install(config: HubConfig) {
    let mut fresh = false;
    let hub = HUB.get_or_init(|| {
        fresh = true;
        Hub::new(config)
    });
    debug_assert!(fresh, "the remote hub is installed once, before it is used");
    hub.start_reaper(&mut hub.state());
}

/// The connections of this process. Before [`install`] (a mistake: debug builds stop) it is a hub without agent
/// and listener.
pub fn hub() -> &'static Hub {
    HUB.get_or_init(|| {
        debug_assert!(false, "the remote hub is used before it is installed");
        Hub::new(HubConfig::bare())
    })
}

#[derive(Clone)]
enum Conn {
    Sftp(Arc<sftp::SftpFs>),
    Ftp(Arc<ftp::FtpFs>),
}

impl Conn {
    fn fs(&self) -> Arc<dyn RemoteFs> {
        match self {
            Conn::Sftp(c) => c.clone(),
            Conn::Ftp(c) => c.clone(),
        }
    }

    fn alive(&self) -> bool {
        match self {
            Conn::Sftp(c) => c.alive(),
            Conn::Ftp(_) => true,
        }
    }

    /// Someone still holds it (a listing, a job).
    fn in_use(&self) -> bool {
        match self {
            Conn::Sftp(c) => Arc::strong_count(c) > 1,
            Conn::Ftp(c) => Arc::strong_count(c) > 1,
        }
    }
}

struct Entry {
    conn: Conn,
    used: Instant,
}

#[derive(Default)]
struct State {
    conns: HashMap<Server, Entry>,
    passwords: HashMap<Server, Secret>,
    /// One lock per server, so two tabs do not connect the same server twice at once.
    connecting: HashMap<Server, Arc<Mutex<()>>>,
    reaper: bool,
}

pub struct Hub {
    env: Env,
    /// Where the user's SSH agent is; `None`: logins go without the agent.
    agent: Option<Arc<dyn AgentSocket>>,
    state: Mutex<State>,
    on_change: Option<Box<dyn Fn() + Send + Sync>>,
    log: Box<dyn Fn(&str) + Send + Sync>,
    /// Counts the changes of the connected servers.
    version: std::sync::atomic::AtomicU64,
}

impl Hub {
    fn new(config: HubConfig) -> Hub {
        let HubConfig { env, agent, on_change, log } = config;
        Hub { env, agent, state: Mutex::default(), on_change, log, version: Default::default() }
    }

    /// Starts the thread that closes idle connections, unless it runs; one that cannot start is logged and tried
    /// again at the next connect.
    fn start_reaper(&self, state: &mut State) {
        if state.reaper {
            return;
        }
        match std::thread::Builder::new().name("remote-idle".into()).spawn(|| reap(hub())) {
            Ok(_) => state.reaper = true,
            Err(e) => (self.log)(&format!("filemar: cannot start the remote-idle thread: {e}")),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Connects `server` with what the user gave (a new connection, also when one exists). A password that worked
    /// is kept in memory for this session.
    pub fn login(&self, server: &Server, login: &Login) -> Result<Arc<dyn RemoteFs>, ConnectError> {
        let lock = self.state().connecting.entry(server.clone()).or_default().clone();
        let _connecting = lock.lock().unwrap_or_else(|e| e.into_inner());
        self.open(server, login)
    }

    fn open(&self, server: &Server, login: &Login) -> Result<Arc<dyn RemoteFs>, ConnectError> {
        let password = login.password.clone().or_else(|| self.state().passwords.get(server).cloned());
        let ftp = |security| ftp::FtpFs::connect(server, security, password.as_ref()).map(|c| Conn::Ftp(Arc::new(c)));
        let conn = match server.scheme {
            Protocol::Sftp => Conn::Sftp(Arc::new(sftp::connect(
                server,
                &self.env,
                self.agent.as_deref(),
                password.as_ref(),
                login.accept_host_key.as_ref(),
            )?)),
            Protocol::Ftp => ftp(ftp::Security::Plain)?,
            Protocol::Ftps => ftp(ftp::Security::ExplicitTls)?,
        };
        let fs = conn.fs();
        {
            let mut state = self.state();
            if let Some(password) = password {
                state.passwords.insert(server.clone(), password);
            }
            state.conns.insert(server.clone(), Entry { conn, used: Instant::now() });
            self.start_reaper(&mut state);
        }
        self.changed();
        Ok(fs)
    }

    /// Closes the connection to `server` and forgets its password.
    pub fn disconnect(&self, server: &Server) {
        let closed = {
            let mut state = self.state();
            state.passwords.remove(server);
            state.conns.remove(server)
        };
        if closed.is_some() {
            self.changed();
        }
    }

    pub fn is_connected(&self, server: &Server) -> bool {
        self.state().conns.get(server).is_some_and(|e| e.conn.alive())
    }

    /// The servers connected now.
    pub fn connected(&self) -> Vec<Server> {
        let mut servers: Vec<Server> =
            self.state().conns.iter().filter(|(_, e)| e.conn.alive()).map(|(s, _)| s.clone()).collect();
        servers.sort();
        servers
    }

    /// Grows whenever a connection comes or goes.
    pub fn version(&self) -> u64 {
        self.version.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The folder the login of a connected server starts in (no I/O: `None` when it is not connected).
    pub fn home(&self, server: &Server) -> Option<ServerPath> {
        let fs = self.state().conns.get(server)?.conn.fs();
        fs.home().ok()
    }

    fn changed(&self) {
        self.version.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Some(on_change) = &self.on_change {
            on_change();
        }
    }
}

impl RemoteHub for Hub {
    fn connect(&self, server: &Server) -> Result<Arc<dyn RemoteFs>, ConnectError> {
        {
            let mut state = self.state();
            if let Some(entry) = state.conns.get_mut(server).filter(|e| e.conn.alive()) {
                entry.used = Instant::now();
                return Ok(entry.conn.fs());
            }
        }
        let lock = self.state().connecting.entry(server.clone()).or_default().clone();
        let _connecting = lock.lock().unwrap_or_else(|e| e.into_inner());
        // Another thread may have connected while this one waited.
        if let Some(entry) = self.state().conns.get(server).filter(|e| e.conn.alive()) {
            return Ok(entry.conn.fs());
        }
        self.open(server, &Login::default())
    }
}

/// Closes idle and lost connections, forever (one thread per process).
fn reap(hub: &Hub) {
    loop {
        std::thread::sleep(REAP_EVERY);
        let closed: Vec<Conn> = {
            let mut state = hub.state();
            let gone: Vec<Server> = state
                .conns
                .iter()
                .filter(|(_, e)| !e.conn.alive() || (!e.conn.in_use() && e.used.elapsed() >= IDLE))
                .map(|(s, _)| s.clone())
                .collect();
            gone.iter().filter_map(|s| state.conns.remove(s)).map(|e| e.conn).collect()
        };
        // Closed outside the lock (an SSH disconnect waits for the server).
        if !closed.is_empty() {
            drop(closed);
            hub.changed();
        }
    }
}
