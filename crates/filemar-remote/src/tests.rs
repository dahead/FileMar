//! Against a real OpenSSH server started for the test as the current user (own host key, own client key, own
//! `~/.ssh` folder; no agent): skipped where `sshd` is missing.

use super::*;
use filemar_core::control::Control;
use filemar_core::file_ops::{FixedDecision, OpKind, OpRequest, Progress, Resolution};
use filemar_core::remote::{Protocol, RemoteHub, Server, transfer};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

struct Sshd {
    child: Child,
    port: u16,
    home: tempfile::TempDir,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn keygen(path: &Path) {
    let ok = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(path)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ssh-keygen");
}

fn start_sshd() -> Option<Sshd> {
    let sshd = ["/usr/bin/sshd", "/usr/sbin/sshd"].into_iter().find(|p| Path::new(p).exists())?;
    let home = tempfile::tempdir().unwrap();
    let ssh = home.path().join(".ssh");
    std::fs::create_dir(&ssh).unwrap();
    keygen(&home.path().join("host_key"));
    keygen(&ssh.join("id_ed25519"));
    std::fs::copy(ssh.join("id_ed25519.pub"), home.path().join("authorized_keys")).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let config = format!(
        "Port {port}\nListenAddress 127.0.0.1\nHostKey {0}/host_key\nAuthorizedKeysFile {0}/authorized_keys\n\
         PidFile none\nUsePAM no\nStrictModes no\nPasswordAuthentication no\nSubsystem sftp internal-sftp\n",
        home.path().display()
    );
    std::fs::write(home.path().join("sshd_config"), config).unwrap();
    let child = Command::new(sshd)
        .args(["-D", "-e", "-f"])
        .arg(home.path().join("sshd_config"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let server = Sshd { child, port, home };
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Some(server);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    None
}

#[test]
fn sftp_against_openssh() {
    let Some(sshd) = start_sshd() else {
        eprintln!("sshd not found: skipped");
        return;
    };
    let hub = Hub::new(Env { home: sshd.home.path().to_path_buf(), agent: false });
    let server =
        Server { protocol: Protocol::Sftp, user: String::new(), host: "127.0.0.1".into(), port: Some(sshd.port) };

    // An unknown host key must be accepted first; it is then remembered.
    let error = hub.connect(&server).err().expect("unknown host");
    let Some(Problem::UnknownHostKey { fingerprint, .. }) = problem(&error).cloned() else { panic!("{error}") };
    let login = Login { password: None, accept_host_key: Some(fingerprint) };
    let fs = hub.login(&server, &login).expect("login with the key");
    assert!(std::fs::read_to_string(sshd.home.path().join(".ssh/known_hosts")).unwrap().contains("[127.0.0.1]"));
    assert!(hub.is_connected(&server));

    let root = sshd.home.path().join("data");
    std::fs::create_dir(&root).unwrap();
    let dir = format!("{}/sub", root.display());
    fs.make_dir(&dir).unwrap();
    let mut w = fs.create(&format!("{dir}/a.txt")).unwrap();
    w.write_all(&vec![7u8; 300_000]).unwrap();
    w.finish().unwrap();
    let mut names = Vec::new();
    fs.list(&dir, &mut |n, m| names.push((n.to_owned(), m.size)), &|| false).unwrap();
    assert_eq!(names, [("a.txt".to_owned(), 300_000)]);
    let mut back = Vec::new();
    fs.open_read(&format!("{dir}/a.txt")).unwrap().read_to_end(&mut back).unwrap();
    assert_eq!(back.len(), 300_000);
    assert!(fs.stat(&dir).unwrap().is_dir());
    assert_eq!(fs.stat(&format!("{dir}/none")).unwrap_err().kind(), io::ErrorKind::NotFound);
    fs.rename(&format!("{dir}/a.txt"), &format!("{dir}/b.txt")).unwrap();

    // A folder down and up again through the transfer engine, with a fresh connect from the hub.
    let local = tempfile::tempdir().unwrap();
    let remote_dir = format!("sftp://127.0.0.1:{}{dir}", sshd.port);
    let run = |kind, sources: Vec<std::path::PathBuf>, target: &str| {
        let request = OpRequest { kind, sources, target: Some(target.into()) };
        transfer::run(&request, &hub, &FixedDecision(Resolution::Replace), &Control::new(), &Progress::default())
    };
    let out = run(OpKind::Copy, vec![remote_dir.clone().into()], local.path().to_str().unwrap());
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(std::fs::metadata(local.path().join("sub/b.txt")).unwrap().len(), 300_000);
    let up = format!("sftp://127.0.0.1:{}{}", sshd.port, root.display());
    let out = run(OpKind::Move, vec![local.path().join("sub")], &format!("{up}/sub"));
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert!(root.join("sub/sub/b.txt").is_file());
    assert!(!local.path().join("sub").exists());

    hub.disconnect(&server);
    assert!(!hub.is_connected(&server));
    // Connecting again needs nothing from the user: the key is known now.
    assert!(hub.connect(&server).is_ok());
}

#[test]
fn a_changed_host_key_is_refused() {
    let Some(sshd) = start_sshd() else { return };
    let other = tempfile::tempdir().unwrap();
    keygen(&other.path().join("k"));
    let key = std::fs::read_to_string(other.path().join("k.pub")).unwrap();
    let line = format!("[127.0.0.1]:{} {}", sshd.port, key.trim());
    std::fs::write(sshd.home.path().join(".ssh/known_hosts"), line + "\n").unwrap();
    let hub = Hub::new(Env { home: sshd.home.path().to_path_buf(), agent: false });
    let server =
        Server { protocol: Protocol::Sftp, user: String::new(), host: "127.0.0.1".into(), port: Some(sshd.port) };
    let error = hub.connect(&server).err().expect("refused");
    assert!(matches!(problem(&error), Some(Problem::ChangedHostKey { line: 1, .. })), "{error}");
}

/// Against an FTP server named by `FILEMAR_TEST_FTP` (`host:port`, user `u`, password `p`, writable); skipped
/// without it (`python -m pyftpdlib -p 2121 -u u -P p -w -d <folder>` is one).
#[test]
fn ftp_against_a_server() {
    let Ok(address) = std::env::var("FILEMAR_TEST_FTP") else { return };
    let (host, port) = address.rsplit_once(':').unwrap();
    let server = Server { protocol: Protocol::Ftp, user: "u".into(), host: host.into(), port: port.parse().ok() };
    let hub = Hub::new(Env { home: std::env::temp_dir(), agent: false });
    let error = hub.connect(&server).err().expect("no password yet");
    assert_eq!(problem(&error), Some(&Problem::NeedsPassword { wrong: false }));
    let wrong = Login { password: Some("x".into()), accept_host_key: None };
    let error = hub.login(&server, &wrong).err().expect("wrong password");
    assert_eq!(problem(&error), Some(&Problem::NeedsPassword { wrong: true }));
    let fs = hub.login(&server, &Login { password: Some("p".into()), accept_host_key: None }).unwrap();
    let _ = fs.remove_file("/t/f b.txt");
    let _ = fs.remove_dir("/t");
    fs.make_dir("/t").unwrap();
    let mut w = fs.create("/t/f b.txt").unwrap();
    w.write_all(&vec![1u8; 100_000]).unwrap();
    w.finish().unwrap();
    let mut names = Vec::new();
    fs.list("/t", &mut |n, m| names.push((n.to_owned(), m.size)), &|| false).unwrap();
    assert_eq!(names, [("f b.txt".to_owned(), 100_000)]);
    assert_eq!(fs.stat("/t/f b.txt").unwrap().meta.size, 100_000);
    assert!(fs.stat("/t").unwrap().is_dir());
    let mut back = Vec::new();
    fs.open_read("/t/f b.txt").unwrap().read_to_end(&mut back).unwrap();
    assert_eq!(back.len(), 100_000);
    // The connection is free again after the download.
    let local = tempfile::tempdir().unwrap();
    let request = OpRequest {
        kind: OpKind::Move,
        sources: vec![format!("ftp://u@{address}/t").into()],
        target: Some(local.path().to_path_buf()),
    };
    let out = transfer::run(&request, &hub, &FixedDecision(Resolution::Replace), &Control::new(), &Progress::default());
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(std::fs::metadata(local.path().join("t/f b.txt")).unwrap().len(), 100_000);
    assert_eq!(fs.stat("/t").unwrap_err().kind(), io::ErrorKind::NotFound);
}
