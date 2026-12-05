//! An FTP or FTPS server as a [`RemoteFs`]. FTP does one thing per connection at a time (a transfer blocks its
//! control connection), so every call takes a connection from a small idle list or opens a new one, and gives it
//! back when done; a download or upload keeps its connection until it ends. FTPS is explicit TLS (`AUTH TLS`) with
//! the system's root certificates. Without a user the login is anonymous.

use crate::common::other;
use crate::ftp_list::{self, ListCommand};
use crate::login::{Problem, Secret};
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::ItemMeta;
use filemar_fs::path::FileName;
use filemar_fs::server::{HostName, RemoteFs, RemoteMeta, RemoteWriter, Server, ServerPath, UserName};
use filemar_fs::time::Timestamp;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use suppaftp::types::FileType;
use suppaftp::{FtpError, RustlsConnector, RustlsFtpStream, Status};

type Stream = RustlsFtpStream;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// A control or data connection that sends nothing for this long is dead.
const DATA_TIMEOUT: Duration = Duration::from_secs(60);
/// Idle connections kept per server.
const KEEP: usize = 3;

/// Whether the control and data connections are encrypted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Security {
    Plain,
    /// `AUTH TLS` on the FTP port (FTPS).
    ExplicitTls,
}

/// Who logs in.
enum Account {
    /// A server without a user: `anonymous`, with the customary `anonymous@` as the password.
    Anonymous,
    User {
        name: UserName,
        password: Option<Secret>,
    },
}

impl Account {
    /// The user and password the server is sent.
    fn credentials(&self) -> (&str, &str) {
        match self {
            Account::Anonymous => ("anonymous", "anonymous@"),
            Account::User { name, password } => (name.as_str(), password.as_ref().map_or("", Secret::expose)),
        }
    }

    /// A refusal of this login means a wrong password, not a missing one.
    fn has_password(&self) -> bool {
        match self {
            Account::Anonymous => true,
            Account::User { password, .. } => password.is_some(),
        }
    }
}

struct Login {
    host: HostName,
    port: u16,
    account: Account,
    security: Security,
}

pub(crate) struct FtpFs {
    login: Login,
    idle: Arc<Mutex<Vec<Stream>>>,
    home: ServerPath,
    listing: ListCommand,
}

impl FtpFs {
    pub(crate) fn connect(server: &Server, security: Security, password: Option<&Secret>) -> io::Result<FtpFs> {
        let account = match &server.user {
            None => Account::Anonymous,
            Some(name) => Account::User { name: name.clone(), password: password.cloned() },
        };
        let login = Login { host: server.host.clone(), port: server.port_or_default(), account, security };
        let mut first = open(&login, login.account.has_password())?;
        let home = first.pwd().map_or_else(|_| ServerPath::root(), |pwd| ServerPath::normalized(&pwd));
        let listing = match first.feat().is_ok_and(|f| f.keys().any(|k| k.eq_ignore_ascii_case("MLST"))) {
            true => ListCommand::Mlsd,
            false => ListCommand::List,
        };
        Ok(FtpFs { login, idle: Arc::new(Mutex::new(vec![first])), home, listing })
    }

    fn take(&self) -> io::Result<Stream> {
        let reused = self.idle.lock().unwrap_or_else(|e| e.into_inner()).pop();
        match reused {
            // A connection the server closed meanwhile is replaced.
            Some(mut s) => match s.noop() {
                Ok(()) => Ok(s),
                Err(_) => open(&self.login, true),
            },
            None => open(&self.login, true),
        }
    }

    /// Runs `f` on a connection; a refused command keeps the connection, a broken one is dropped.
    fn with<R>(&self, f: impl FnOnce(&mut Stream) -> Result<R, FtpError>) -> io::Result<R> {
        let mut stream = self.take()?;
        match f(&mut stream) {
            Ok(r) => {
                give(&self.idle, stream);
                Ok(r)
            }
            Err(e @ FtpError::UnexpectedResponse(_)) => {
                give(&self.idle, stream);
                Err(ftp_error(e))
            }
            Err(e) => Err(ftp_error(e)),
        }
    }
}

fn give(idle: &Mutex<Vec<Stream>>, stream: Stream) {
    let mut idle = idle.lock().unwrap_or_else(|e| e.into_inner());
    if idle.len() < KEEP {
        idle.push(stream);
    }
}

/// A new logged-in connection in binary mode. `has_password`: a refused login is a wrong password, not a missing one.
fn open(login: &Login, has_password: bool) -> io::Result<Stream> {
    // Every address the name has, in turn (`localhost` is `::1` first, a server may listen on IPv4 alone).
    let mut last = io::Error::new(io::ErrorKind::NotFound, filemar_i18n::t("remote.address_not_resolved"));
    let mut tcp = None;
    for address in (login.host.as_str(), login.port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(connected) => {
                tcp = Some(connected);
                break;
            }
            Err(e) => last = e,
        }
    }
    let tcp = tcp.ok_or(last)?;
    let _ = tcp.set_read_timeout(Some(DATA_TIMEOUT));
    // Data connections go to the control connection's server whatever address PASV names (a server behind NAT
    // names its private one, a hostile one any machine on the network), with time limits like the control
    // connection: a stalled transfer ends instead of holding its job for good.
    let mut stream = Stream::connect_with_stream(tcp).map_err(ftp_error)?.passive_stream_builder(|address| {
        let data = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(FtpError::ConnectionError)?;
        let _ = data.set_read_timeout(Some(DATA_TIMEOUT));
        let _ = data.set_write_timeout(Some(DATA_TIMEOUT));
        Ok(data)
    });
    stream.set_passive_nat_workaround(true);
    match login.security {
        Security::Plain => {}
        Security::ExplicitTls => {
            stream = stream.into_secure(tls_connector()?, login.host.as_str()).map_err(ftp_error)?
        }
    }
    let (user, password) = login.account.credentials();
    match stream.login(user, password) {
        Ok(()) => {}
        Err(FtpError::UnexpectedResponse(r)) if r.status == Status::NotLoggedIn => {
            return Err(Problem::NeedsPassword { wrong: has_password }.into_error());
        }
        Err(e) => return Err(ftp_error(e)),
    }
    stream.transfer_type(FileType::Binary).map_err(ftp_error)?;
    // Names in UTF-8 where the server can (most servers already use it).
    let _ = stream.opts("UTF8", Some("ON"));
    Ok(stream)
}

fn tls_connector() -> io::Result<RustlsConnector> {
    let mut roots = suppaftp::rustls::RootCertStore::empty();
    for cert in rustls_native_certs::load_native_certs().certs {
        let _ = roots.add(cert);
    }
    let provider = Arc::new(suppaftp::rustls::crypto::ring::default_provider());
    let config = suppaftp::rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(RustlsConnector::from(Arc::new(config)))
}

fn ftp_error(e: FtpError) -> io::Error {
    match e {
        FtpError::ConnectionError(e) => e,
        FtpError::UnexpectedResponse(r) => {
            let kind = match r.status {
                Status::FileUnavailable => io::ErrorKind::NotFound,
                Status::NotLoggedIn => io::ErrorKind::PermissionDenied,
                _ => io::ErrorKind::Other,
            };
            let text = String::from_utf8_lossy(&r.body).trim().to_owned();
            io::Error::new(kind, if text.is_empty() { format!("FTP {}", r.status.code()) } else { text })
        }
        e => other(e),
    }
}

impl RemoteFs for FtpFs {
    fn home(&self) -> io::Result<ServerPath> {
        Ok(self.home.clone())
    }

    fn list(&self, dir: &ServerPath, visit: &mut dyn FnMut(&FileName, ItemMeta), control: &Control) -> io::Result<()> {
        let dir = dir.as_str();
        let lines = match self.listing {
            ListCommand::Mlsd => self.with(|s| s.mlsd(Some(dir)))?,
            // `LIST <path>` breaks on names with spaces on some servers: change into the folder first.
            ListCommand::List => self.with(|s| {
                s.cwd(dir)?;
                s.list(None)
            })?,
        };
        for line in &lines {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            if let Some(listed) = self.listing.parse(line)
                && let Some(name) = FileName::new(&listed.name)
            {
                visit(&name, listed.meta);
            }
        }
        Ok(())
    }

    fn stat(&self, path: &ServerPath) -> io::Result<RemoteMeta> {
        let (Some(folder), Some(name)) = (path.parent(), path.name()) else { return Ok(ftp_list::root()) };
        match self.listing {
            ListCommand::Mlsd => {
                let line = self.with(|s| s.mlst(Some(path.as_str())))?;
                return ftp_list::parse_mlst(&line).ok_or_else(not_found);
            }
            ListCommand::List => {}
        }
        // Without MLST: the item's line in its folder's listing.
        let mut found = None;
        self.list(
            &folder,
            &mut |n, meta| {
                if n.as_str() == name {
                    found = Some(meta);
                }
            },
            Control::never(),
        )?;
        found.map(|meta| RemoteMeta { meta, ..Default::default() }).ok_or_else(not_found)
    }

    fn open_read(&self, path: &ServerPath) -> io::Result<Box<dyn Read + Send>> {
        let mut stream = self.take()?;
        let transfer = stream.retr_as_stream(path.as_str()).map_err(ftp_error)?;
        Ok(Box::new(Transfer { transfer: Some(transfer), stream: Some(stream), idle: self.idle.clone() }))
    }

    fn create(&self, path: &ServerPath) -> io::Result<Box<dyn RemoteWriter>> {
        let mut stream = self.take()?;
        let transfer = stream.put_with_stream(path.as_str()).map_err(ftp_error)?;
        Ok(Box::new(Transfer { transfer: Some(transfer), stream: Some(stream), idle: self.idle.clone() }))
    }

    fn make_dir(&self, path: &ServerPath) -> io::Result<()> {
        self.with(|s| s.mkdir(path.as_str()))
    }

    fn rename(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        self.with(|s| s.rename(from.as_str(), to.as_str()))
    }

    fn remove_file(&self, path: &ServerPath) -> io::Result<()> {
        self.with(|s| s.rm(path.as_str()))
    }

    fn remove_dir(&self, path: &ServerPath) -> io::Result<()> {
        self.with(|s| s.rmdir(path.as_str()))
    }

    fn set_modified(&self, path: &ServerPath, time: Timestamp) -> io::Result<()> {
        let Some(time) = chrono::DateTime::from_timestamp(time.unix(), 0) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        // MFMT (draft-somers-ftp-mfxx), widely supported; ignored where not.
        let command = format!("MFMT {} {path}", time.format("%Y%m%d%H%M%S"));
        let _ = self.with(|s| s.custom_command(command, &[Status::File]));
        Ok(())
    }
}

/// The end of a data connection (the TLS stream type of suppaftp has no public name).
trait Finish: Read + Write + Send {
    fn finish(self) -> Result<(), FtpError>;
}

impl<T: suppaftp::TlsStream + Send> Finish for suppaftp::TransferStream<T>
where
    suppaftp::TransferStream<T>: Read + Write,
{
    fn finish(self) -> Result<(), FtpError> {
        suppaftp::TransferStream::finish(self)
    }
}

/// A download or upload: the data connection and the control connection it runs on, given back when complete.
struct Transfer<S: Finish> {
    transfer: Option<S>,
    stream: Option<Stream>,
    idle: Arc<Mutex<Vec<Stream>>>,
}

impl<S: Finish> Transfer<S> {
    fn end(&mut self) -> io::Result<()> {
        if let Some(transfer) = self.transfer.take() {
            transfer.finish().map_err(ftp_error)?;
            if let Some(stream) = self.stream.take() {
                give(&self.idle, stream);
            }
        }
        Ok(())
    }
}

impl<S: Finish> Read for Transfer<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(transfer) = self.transfer.as_mut() else { return Ok(0) };
        let n = transfer.read(buf)?;
        if n == 0 {
            self.end()?;
        }
        Ok(n)
    }
}

impl<S: Finish> Write for Transfer<S> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.transfer.as_mut().ok_or(io::ErrorKind::BrokenPipe)?.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.transfer.as_mut().map_or(Ok(()), Write::flush)
    }
}

impl<S: Finish> RemoteWriter for Transfer<S> {
    fn finish(mut self: Box<Self>) -> io::Result<()> {
        self.end()
    }
}

fn not_found() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, filemar_i18n::t("common.not_found"))
}
