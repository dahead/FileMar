//! An SFTP server as a [`RemoteFs`]: one SSH connection with one SFTP channel; every call blocks its (non-runtime)
//! thread on the SSH runtime. Reads are pipelined by `russh-sftp`.

use crate::agent::AgentSocket;
use crate::common::{Env, other, timed_out};
use crate::login::Secret;
use crate::runtime;
use crate::sftp_auth::{self, Client, Target};
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::{Attrs, ItemKind, ItemMeta};
use filemar_fs::path::FileName;
use filemar_fs::server::{RemoteFs, RemoteMeta, RemoteWriter, Server, ServerPath};
use filemar_fs::time::Timestamp;
use russh::client::Handle;
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::{File, Metadata};
use russh_sftp::protocol::StatusCode;
use std::io::{self, Read, Write};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

pub(crate) struct SftpFs {
    session: SftpSession,
    /// `None` only while dropping.
    handle: Option<Handle<Client>>,
    home: ServerPath,
}

/// Connects and opens the SFTP channel; `agent`: where the user's SSH agent is, if the app said so.
pub(crate) fn connect(
    server: &Server,
    env: &Env,
    agent: Option<&dyn AgentSocket>,
    password: Option<&Secret>,
    accept: Option<&str>,
) -> io::Result<SftpFs> {
    let target = Target::of(server, env);
    runtime::block_on(async {
        let handle = sftp_auth::connect(&target, env, agent, password, accept).await?;
        let channel = handle.channel_open_session().await.map_err(other)?;
        channel.request_subsystem(true, "sftp").await.map_err(other)?;
        let session = SftpSession::new(channel.into_stream()).await.map_err(sftp_error)?;
        let home =
            session.canonicalize(".").await.map_or_else(|_| ServerPath::root(), |at| ServerPath::normalized(&at));
        Ok(SftpFs { session, handle: Some(handle), home })
    })
}

impl SftpFs {
    pub(crate) fn alive(&self) -> bool {
        self.handle.as_ref().is_some_and(|h| !h.is_closed())
    }
}

impl Drop for SftpFs {
    fn drop(&mut self) {
        // Says goodbye to the server; the session itself ends with the handle.
        if let Some(handle) = self.handle.take() {
            runtime::spawn(async move {
                let _ = handle.disconnect(russh::Disconnect::ByApplication, "", "").await;
            });
        }
    }
}

fn sftp_error(e: SftpError) -> io::Error {
    match e {
        SftpError::Status(status) => {
            let kind = match status.status_code {
                StatusCode::NoSuchFile => io::ErrorKind::NotFound,
                StatusCode::PermissionDenied => io::ErrorKind::PermissionDenied,
                StatusCode::OpUnsupported => io::ErrorKind::Unsupported,
                _ => io::ErrorKind::Other,
            };
            let text =
                if status.error_message.is_empty() { status.status_code.to_string() } else { status.error_message };
            io::Error::new(kind, text)
        }
        SftpError::Timeout => timed_out(),
        e => other(e),
    }
}

fn item_meta(name: &str, m: &Metadata) -> ItemMeta {
    let target = if m.is_dir() { ItemKind::Folder } else { ItemKind::File };
    ItemMeta {
        kind: if m.is_symlink() { ItemKind::link_to(target) } else { target },
        attrs: Attrs::NONE.with_unix_name(name.as_bytes()),
        size: if m.is_dir() { 0 } else { m.size.unwrap_or(0) },
        modified: m.mtime.and_then(|t| Timestamp::from_unix(t.into())),
        accessed: m.atime.and_then(|t| Timestamp::from_unix(t.into())),
        ..Default::default()
    }
}

impl RemoteFs for SftpFs {
    fn home(&self) -> io::Result<ServerPath> {
        Ok(self.home.clone())
    }

    fn list(&self, dir: &ServerPath, visit: &mut dyn FnMut(&FileName, ItemMeta), control: &Control) -> io::Result<()> {
        let entries = runtime::block_on(self.session.read_dir(dir.as_str())).map_err(sftp_error)?;
        for entry in entries {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            let Some(name) = FileName::new(&entry.file_name()) else { continue };
            let mut meta = item_meta(name.as_str(), &entry.metadata());
            if meta.kind.is_link() {
                // A link to a folder opens like a folder.
                let path = dir.join(&name);
                if let Ok(target) = runtime::block_on(self.session.metadata(path.as_str())) {
                    let target = item_meta(name.as_str(), &target);
                    meta = ItemMeta { kind: ItemKind::link_to(target.kind), ..target };
                }
            }
            visit(&name, meta);
        }
        Ok(())
    }

    fn stat(&self, path: &ServerPath) -> io::Result<RemoteMeta> {
        // A link stays a link, as in `list`: a link to a folder is never walked into (deleting it must not empty its
        // target). A broken link describes itself.
        let link = runtime::block_on(self.session.symlink_metadata(path.as_str())).map_err(sftp_error)?;
        let is_link = link.is_symlink();
        let m = if is_link { runtime::block_on(self.session.metadata(path.as_str())).unwrap_or(link) } else { link };
        let mut meta = item_meta(path.name().unwrap_or_default(), &m);
        if is_link {
            meta.kind = ItemKind::link_to(meta.kind);
        }
        Ok(RemoteMeta {
            meta,
            mode: m.permissions.map(|p| p & 0o7777),
            owner: m.user.clone().or_else(|| m.uid.map(|u| u.to_string())),
            group: m.group.clone().or_else(|| m.gid.map(|g| g.to_string())),
        })
    }

    fn open_read(&self, path: &ServerPath) -> io::Result<Box<dyn Read + Send>> {
        let file = runtime::block_on(self.session.open(path.as_str())).map_err(sftp_error)?;
        Ok(Box::new(Reader(file)))
    }

    fn create(&self, path: &ServerPath) -> io::Result<Box<dyn RemoteWriter>> {
        let file = runtime::block_on(self.session.create(path.as_str())).map_err(sftp_error)?;
        Ok(Box::new(Writer(Some(file))))
    }

    fn make_dir(&self, path: &ServerPath) -> io::Result<()> {
        runtime::block_on(self.session.create_dir(path.as_str())).map_err(sftp_error)
    }

    fn rename(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        runtime::block_on(self.session.rename(from.as_str(), to.as_str())).map_err(sftp_error)
    }

    fn remove_file(&self, path: &ServerPath) -> io::Result<()> {
        runtime::block_on(self.session.remove_file(path.as_str())).map_err(sftp_error)
    }

    fn remove_dir(&self, path: &ServerPath) -> io::Result<()> {
        runtime::block_on(self.session.remove_dir(path.as_str())).map_err(sftp_error)
    }

    fn set_modified(&self, path: &ServerPath, time: Timestamp) -> io::Result<()> {
        // SFTP version 3 carries unsigned 32-bit seconds: 1970 to 2106.
        let t = u32::try_from(time.unix()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let attrs = Metadata { atime: Some(t), mtime: Some(t), ..Metadata::empty() };
        runtime::block_on(self.session.set_metadata(path.as_str(), attrs)).map_err(sftp_error)
    }

    fn set_mode(&self, path: &ServerPath, mode: u32) -> io::Result<()> {
        let attrs = Metadata { permissions: Some(mode), ..Metadata::empty() };
        runtime::block_on(self.session.set_metadata(path.as_str(), attrs)).map_err(sftp_error)
    }
}

struct Reader(File);

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        runtime::block_on(self.0.read(buf))
    }
}

struct Writer(Option<File>);

impl Write for Writer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let file = self.0.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        // All of it in one wait: the writes go out pipelined.
        runtime::block_on(file.write_all(buf)).map(|()| buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let file = self.0.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        runtime::block_on(file.flush())
    }
}

impl RemoteWriter for Writer {
    fn finish(mut self: Box<Self>) -> io::Result<()> {
        let mut file = self.0.take().ok_or(io::ErrorKind::BrokenPipe)?;
        runtime::block_on(async move {
            file.flush().await?;
            file.shutdown().await
        })
    }
}
