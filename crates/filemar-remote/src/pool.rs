//! The connections: one per server, handed out to every tab and job ([`RemoteHub`]), connected again when lost and
//! closed when nobody used them for [`IDLE`]. A connect without the user ([`RemoteHub::connect`]) uses the keys and
//! a password given earlier in this session; [`Hub::login`] is the connect of the "Connect to server" dialog.

use crate::agent::AgentSocket;
use crate::common::Env;
use crate::login::Login;
use crate::{ftp, sftp};
use filemar_fs::server::{Protocol, RemoteFs, RemoteHub, Server};
use std::collections::HashMap;
use std::io;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// A connection nobody used for this long is closed (connected again on the next use).
const IDLE: Duration = Duration::from_secs(5 * 60);
const REAP_EVERY: Duration = Duration::from_secs(30);

static HUB: LazyLock<Hub> = LazyLock::new(|| Hub::new(Env::system()));

/// The connections of this process.
pub fn hub() -> &'static Hub {
    &HUB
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
    passwords: HashMap<Server, String>,
    /// One lock per server, so two tabs do not connect the same server twice at once.
    connecting: HashMap<Server, Arc<Mutex<()>>>,
    reaper: bool,
}

type Listener = Box<dyn Fn() + Send + Sync>;

pub struct Hub {
    env: Env,
    /// Where the user's SSH agent is; until the app hands it over, logins go without the agent.
    agent: OnceLock<Arc<dyn AgentSocket>>,
    state: Mutex<State>,
    listeners: Mutex<Vec<Listener>>,
    /// Counts the changes of the connected servers.
    version: std::sync::atomic::AtomicU64,
}

impl Hub {
    fn new(env: Env) -> Hub {
        Hub {
            env,
            agent: OnceLock::new(),
            state: Mutex::default(),
            listeners: Mutex::default(),
            version: Default::default(),
        }
    }

    /// Logins ask the SSH agent behind `agent` for keys (the app calls it once at start, before any connect; later
    /// calls are ignored).
    pub fn use_agent(&self, agent: Arc<dyn AgentSocket>) {
        let _ = self.agent.set(agent);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Connects `server` with what the user gave (a new connection, also when one exists). A password that worked
    /// is kept in memory for this session.
    pub fn login(&self, server: &Server, login: &Login) -> io::Result<Arc<dyn RemoteFs>> {
        let lock = self.state().connecting.entry(server.clone()).or_default().clone();
        let _connecting = lock.lock().unwrap_or_else(|e| e.into_inner());
        self.open(server, login)
    }

    fn open(&self, server: &Server, login: &Login) -> io::Result<Arc<dyn RemoteFs>> {
        let password = login.password.clone().or_else(|| self.state().passwords.get(server).cloned());
        let conn = match server.protocol {
            Protocol::Sftp => Conn::Sftp(Arc::new(sftp::connect(
                server,
                &self.env,
                self.agent.get().map(|a| &**a),
                password.as_deref(),
                login.accept_host_key.as_deref(),
            )?)),
            Protocol::Ftp | Protocol::Ftps => Conn::Ftp(Arc::new(ftp::FtpFs::connect(server, password.as_deref())?)),
        };
        let fs = conn.fs();
        {
            let mut state = self.state();
            if let Some(password) = password {
                state.passwords.insert(server.clone(), password);
            }
            state.conns.insert(server.clone(), Entry { conn, used: Instant::now() });
            // A reaper that did not start is tried again at the next connect.
            if !state.reaper {
                match std::thread::Builder::new().name("remote-idle".into()).spawn(|| reap(hub())) {
                    Ok(_) => state.reaper = true,
                    Err(e) => eprintln!("filemar: cannot start the remote-idle thread: {e}"),
                }
            }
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

    /// Calls `listener` (from any thread) whenever a connection comes or goes.
    pub fn on_change(&self, listener: impl Fn() + Send + Sync + 'static) {
        self.listeners.lock().unwrap_or_else(|e| e.into_inner()).push(Box::new(listener));
    }

    /// Grows whenever a connection comes or goes.
    pub fn version(&self) -> u64 {
        self.version.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The folder the login of a connected server starts in (no I/O: `None` when it is not connected).
    pub fn home(&self, server: &Server) -> Option<String> {
        let fs = self.state().conns.get(server)?.conn.fs();
        fs.home().ok()
    }

    fn changed(&self) {
        self.version.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        for listener in self.listeners.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            listener();
        }
    }
}

impl RemoteHub for Hub {
    fn connect(&self, server: &Server) -> io::Result<Arc<dyn RemoteFs>> {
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
