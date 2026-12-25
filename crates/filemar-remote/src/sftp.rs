//! An SFTP server as a [`RemoteFs`]: one SSH connection with one SFTP channel; every call blocks its (non-runtime)
//! thread on the SSH runtime. Reads are pipelined by `russh-sftp`. Replacing a file uses the OpenSSH extension
//! `posix-rename@openssh.com`, one atomic step, on a second SFTP channel opened when first needed (`SftpSession`
//! neither tells the server's extensions nor sends them); a server without it gets [`RemoteFs::replace`]'s way.

use crate::agent::AgentSocket;
use crate::common::Env;
use crate::error::RemoteError;
use crate::login::Secret;
use crate::runtime;
use crate::sftp_auth::{self, Client, Target};
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::{Attrs, ItemKind, ItemMeta, Owner, UnixMode};
use filemar_fs::path::FileName;
use filemar_fs::server::{
    ConnectError, HostKeyFingerprint, RemoteFs, RemoteMeta, RemoteWriter, Server, ServerPath, replace_by_renames,
};
use filemar_fs::time::Timestamp;
use russh::client::Handle;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::{File, Metadata};
use russh_sftp::client::{RawSftpSession, SftpSession};
use russh_sftp::protocol::{FileType, Packet, StatusCode};
use std::io::{self, Read, Write};
use std::sync::OnceLock;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

/// The OpenSSH extension that renames onto an existing file in one step (`rename(2)`), and its version.
const POSIX_RENAME: (&str, &str) = ("posix-rename@openssh.com", "1");

pub(crate) struct SftpFs {
    session: SftpSession,
    /// The channel for `posix-rename`, opened on first replace; `None` when the server lacks the extension.
    renamer: OnceLock<Option<RawSftpSession>>,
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
    accept: Option<&HostKeyFingerprint>,
) -> Result<SftpFs, ConnectError> {
    let target = Target::of(server, env);
    runtime::block_on(async {
        let handle = sftp_auth::connect(&target, env, agent, password, accept).await?;
        let channel = handle.channel_open_session().await.map_err(RemoteError::ssh)?;
        channel.request_subsystem(true, "sftp").await.map_err(RemoteError::ssh)?;
        let session = SftpSession::new(channel.into_stream()).await.map_err(RemoteError::sftp)?;
        let home =
            session.canonicalize(".").await.map_or_else(|_| ServerPath::root(), |at| ServerPath::normalized(&at));
        Ok(SftpFs { session, renamer: OnceLock::new(), handle: Some(handle), home })
    })
}

impl SftpFs {
    pub(crate) fn alive(&self) -> bool {
        self.handle.as_ref().is_some_and(|h| !h.is_closed())
    }

    /// The channel for `posix-rename`, opened the first time; `None` when the server does not offer it.
    fn renamer(&self) -> Option<&RawSftpSession> {
        let handle = self.handle.as_ref()?;
        self.renamer.get_or_init(|| runtime::block_on(open_renamer(handle))).as_ref()
    }
}

/// A second SFTP channel, kept if the server offers `posix-rename`.
async fn open_renamer(handle: &Handle<Client>) -> Option<RawSftpSession> {
    let channel = handle.channel_open_session().await.ok()?;
    channel.request_subsystem(true, "sftp").await.ok()?;
    let raw = RawSftpSession::new(channel.into_stream());
    let version = raw.init().await.ok()?;
    let (name, level) = POSIX_RENAME;
    version.extensions.get(name).is_some_and(|v| v == level).then_some(raw)
}

/// Renames `from` onto `to`, replacing it in one step.
fn posix_rename(raw: &RawSftpSession, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
    let mut data = Vec::new();
    for path in [from, to] {
        let bytes = path.as_str().as_bytes();
        let len = u32::try_from(bytes.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        data.extend_from_slice(&len.to_be_bytes());
        data.extend_from_slice(bytes);
    }
    match runtime::block_on(raw.extended(POSIX_RENAME.0, data)).map_err(RemoteError::sftp)? {
        Packet::Status(status) if status.status_code == StatusCode::Ok => Ok(()),
        Packet::Status(status) => Err(RemoteError::sftp(SftpError::Status(status))),
        _ => Err(RemoteError::sftp(SftpError::UnexpectedPacket)),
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

fn item_meta(name: &str, m: &Metadata) -> ItemMeta {
    // Not `Metadata::is_dir`: it only tests the folder's bit, which sockets and block devices have set too.
    let kind = match m.file_type() {
        FileType::Dir => ItemKind::Folder,
        FileType::Symlink => ItemKind::link_to(ItemKind::File),
        FileType::File | FileType::Other => ItemKind::File,
    };
    ItemMeta {
        kind,
        attrs: Attrs::NONE.with_unix_name(name.as_bytes()),
        size: if kind.is_folder() { 0 } else { m.size.unwrap_or(0) },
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
        let entries = runtime::block_on(self.session.read_dir(dir.as_str())).map_err(RemoteError::sftp)?;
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
        let link = runtime::block_on(self.session.symlink_metadata(path.as_str())).map_err(RemoteError::sftp)?;
        let is_link = link.file_type().is_symlink();
        let m = if is_link { runtime::block_on(self.session.metadata(path.as_str())).unwrap_or(link) } else { link };
        let mut meta = item_meta(path.name().unwrap_or_default(), &m);
        if is_link {
            meta.kind = ItemKind::link_to(meta.kind);
        }
        Ok(RemoteMeta {
            meta,
            mode: m.permissions.map(UnixMode::from_bits),
            owner: Owner::named_or(m.user.clone(), m.uid),
            group: Owner::named_or(m.group.clone(), m.gid),
        })
    }

    fn open_read(&self, path: &ServerPath) -> io::Result<Box<dyn Read + Send>> {
        let file = runtime::block_on(self.session.open(path.as_str())).map_err(RemoteError::sftp)?;
        Ok(Box::new(Reader(file)))
    }

    fn create(&self, path: &ServerPath) -> io::Result<Box<dyn RemoteWriter>> {
        let file = runtime::block_on(self.session.create(path.as_str())).map_err(RemoteError::sftp)?;
        Ok(Box::new(Writer(Some(file))))
    }

    fn make_dir(&self, path: &ServerPath) -> io::Result<()> {
        runtime::block_on(self.session.create_dir(path.as_str())).map_err(RemoteError::sftp)
    }

    fn rename(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        runtime::block_on(self.session.rename(from.as_str(), to.as_str())).map_err(RemoteError::sftp)
    }

    fn replace(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        match self.renamer() {
            Some(raw) => posix_rename(raw, from, to),
            None => replace_by_renames(self, from, to),
        }
    }

    fn remove_file(&self, path: &ServerPath) -> io::Result<()> {
        runtime::block_on(self.session.remove_file(path.as_str())).map_err(RemoteError::sftp)
    }

    fn remove_dir(&self, path: &ServerPath) -> io::Result<()> {
        runtime::block_on(self.session.remove_dir(path.as_str())).map_err(RemoteError::sftp)
    }

    fn set_modified(&self, path: &ServerPath, time: Timestamp) -> io::Result<()> {
        // SFTP version 3 carries unsigned 32-bit seconds: 1970 to 2106.
        let t = u32::try_from(time.unix()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let attrs = Metadata { atime: Some(t), mtime: Some(t), ..Metadata::empty() };
        runtime::block_on(self.session.set_metadata(path.as_str(), attrs)).map_err(RemoteError::sftp)
    }

    fn set_mode(&self, path: &ServerPath, mode: UnixMode) -> io::Result<()> {
        let attrs = Metadata { permissions: Some(mode.bits()), ..Metadata::empty() };
        runtime::block_on(self.session.set_metadata(path.as_str(), attrs)).map_err(RemoteError::sftp)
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
