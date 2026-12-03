//! An FTP or FTPS server as a [`RemoteFs`]. FTP does one thing per connection at a time (a transfer blocks its
//! control connection), so every call takes a connection from a small idle list or opens a new one, and gives it
//! back when done; a download or upload keeps its connection until it ends. FTPS is explicit TLS (`AUTH TLS`) with
//! the system's root certificates. Without a user the login is anonymous.

use crate::common::other;
use crate::ftp_list::{self, ListCommand};
use crate::login::Problem;
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::ItemMeta;
use filemar_fs::server::{Protocol, RemoteFs, RemoteMeta, RemoteWriter, Server};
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

struct Login {
    host: String,
    port: u16,
    user: String,
    password: String,
    tls: bool,
}

pub(crate) struct FtpFs {
    login: Login,
    idle: Arc<Mutex<Vec<Stream>>>,
    home: String,
    listing: ListCommand,
}

impl FtpFs {
    pub(crate) fn connect(server: &Server, password: Option<&str>) -> io::Result<FtpFs> {
        let anonymous = server.user.is_empty();
        let login = Login {
            host: server.host.clone(),
            port: server.port_or_default(),
            user: if anonymous { "anonymous".into() } else { server.user.clone() },
            password: password
                .map(str::to_owned)
                .unwrap_or_else(|| if anonymous { "anonymous@".into() } else { String::new() }),
            tls: server.protocol == Protocol::Ftps,
        };
        let mut first = open(&login, password.is_some() || anonymous)?;
        let home = first.pwd().unwrap_or_else(|_| "/".into());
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
    if login.tls {
        stream = stream.into_secure(tls_connector()?, &login.host).map_err(ftp_error)?;
    }
    match stream.login(login.user.as_str(), login.password.as_str()) {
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
    fn home(&self) -> io::Result<String> {
        Ok(self.home.clone())
    }

    fn list(&self, dir: &str, visit: &mut dyn FnMut(&str, ItemMeta), control: &Control) -> io::Result<()> {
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
                && filemar_fs::server::is_plain_name(&listed.name)
            {
                visit(&listed.name, listed.meta);
            }
        }
        Ok(())
    }

    fn stat(&self, path: &str) -> io::Result<RemoteMeta> {
        if path == "/" {
            return Ok(ftp_list::root());
        }
        match self.listing {
            ListCommand::Mlsd => {
                let line = self.with(|s| s.mlst(Some(path)))?;
                return ftp_list::parse_mlst(&line).ok_or_else(not_found);
            }
            ListCommand::List => {}
        }
        // Without MLST: the item's line in its folder's listing.
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let folder = if folder.is_empty() { "/" } else { folder };
        let mut found = None;
        self.list(
            folder,
            &mut |n, meta| {
                if n == name {
                    found = Some(meta);
                }
            },
            Control::never(),
        )?;
        found.map(|meta| RemoteMeta { meta, ..Default::default() }).ok_or_else(not_found)
    }

    fn open_read(&self, path: &str) -> io::Result<Box<dyn Read + Send>> {
        let mut stream = self.take()?;
        let transfer = stream.retr_as_stream(path).map_err(ftp_error)?;
        Ok(Box::new(Transfer { transfer: Some(transfer), stream: Some(stream), idle: self.idle.clone() }))
    }

    fn create(&self, path: &str) -> io::Result<Box<dyn RemoteWriter>> {
        let mut stream = self.take()?;
        let transfer = stream.put_with_stream(path).map_err(ftp_error)?;
        Ok(Box::new(Transfer { transfer: Some(transfer), stream: Some(stream), idle: self.idle.clone() }))
    }

    fn make_dir(&self, path: &str) -> io::Result<()> {
        self.with(|s| s.mkdir(path))
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.with(|s| s.rename(from, to))
    }

    fn remove_file(&self, path: &str) -> io::Result<()> {
        self.with(|s| s.rm(path))
    }

    fn remove_dir(&self, path: &str) -> io::Result<()> {
        self.with(|s| s.rmdir(path))
    }

    fn set_modified(&self, path: &str, time: Timestamp) -> io::Result<()> {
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
