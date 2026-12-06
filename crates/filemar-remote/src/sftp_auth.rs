//! SSH connect and login: the host key against `known_hosts`, then the agent's keys, the key files and a password
//! (also through keyboard-interactive, which servers using PAM ask passwords with).

use crate::agent::{AgentPipe, AgentSocket};
use crate::common::Env;
use crate::error::RemoteError;
use crate::login::Secret;
use filemar_fs::server::{self, HostConfig, Server};
use filemar_fs::server::{ConnectError, ConnectProblem, HostKeyFingerprint, PasswordAttempt};
use russh::client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::agent::client::AgentClient;
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate, known_hosts};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// Checks the host key while connecting; a refusal leaves its reason in `problem`.
pub(crate) struct Client {
    host: String,
    port: u16,
    known_hosts: PathBuf,
    accept: Option<HostKeyFingerprint>,
    problem: Arc<Mutex<Option<ConnectProblem>>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else { return Ok(false) };
        let Some(sha256) = key.fingerprint(HashAlg::Sha256).sha256() else { return Ok(false) };
        let fingerprint = HostKeyFingerprint::new(key.algorithm().to_string(), sha256);
        let problem = match known_hosts::check_known_hosts_path(&self.host, self.port, key, &self.known_hosts) {
            Ok(true) => return Ok(true),
            Ok(false) if self.accept.as_ref() == Some(&fingerprint) => {
                if let Some(folder) = self.known_hosts.parent() {
                    let _ = std::fs::create_dir_all(folder);
                }
                let _ = known_hosts::learn_known_hosts_path(&self.host, self.port, key, &self.known_hosts);
                return Ok(true);
            }
            Err(russh::keys::Error::KeyChanged { line }) => {
                ConnectProblem::ChangedHostKey { key: fingerprint, file: self.known_hosts.clone(), line }
            }
            Ok(false) | Err(_) => ConnectProblem::UnknownHostKey(fingerprint),
        };
        *self.problem.lock().unwrap_or_else(|e| e.into_inner()) = Some(problem);
        Ok(false)
    }
}

/// The connection's address, user and settings after `~/.ssh/config`. The user is the server's, else the one
/// `~/.ssh/config` names, else the local user; empty only when none of them is known (the server refuses it then).
pub(crate) struct Target {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub config: HostConfig,
}

impl Target {
    pub(crate) fn of(server: &Server, env: &Env) -> Target {
        let config = server::ssh_config_for_host(&env.ssh_dir(), env.home(), server.host.as_str());
        let host = config.host_name.clone().unwrap_or_else(|| server.host.to_string());
        let port = server.port.or(config.port).unwrap_or(22);
        let user = server
            .user
            .as_ref()
            .map(|u| u.as_str().to_owned())
            .or_else(|| config.user.clone())
            .or_else(|| Env::user_name().map(|u| u.as_str().to_owned()))
            .unwrap_or_default();
        Target { host, port, user, config }
    }
}

/// Connects and logs in.
pub(crate) async fn connect(
    target: &Target,
    env: &Env,
    agent: Option<&dyn AgentSocket>,
    password: Option<&Secret>,
    accept: Option<&HostKeyFingerprint>,
) -> Result<Handle<Client>, ConnectError> {
    let problem = Arc::new(Mutex::new(None));
    let handler = Client {
        host: target.host.clone(),
        port: target.port,
        known_hosts: env.ssh_dir().join("known_hosts"),
        accept: accept.cloned(),
        problem: problem.clone(),
    };
    let config = Arc::new(client::Config {
        keepalive_interval: Some(Duration::from_secs(30)),
        keepalive_max: 4,
        nodelay: true,
        ..Default::default()
    });
    let connecting = client::connect(config, (target.host.as_str(), target.port), handler);
    let connected = tokio::time::timeout(CONNECT_TIMEOUT, connecting).await.map_err(|_| RemoteError::TimedOut)?;
    let mut handle = match connected {
        Ok(handle) => handle,
        Err(e) => {
            let found = problem.lock().unwrap_or_else(|e| e.into_inner()).take();
            return Err(found.map_or_else(|| RemoteError::ssh(e).into(), ConnectError::NeedsUser));
        }
    };
    login(&mut handle, target, env, agent, password).await?;
    Ok(handle)
}

fn success(result: AuthResult) -> bool {
    matches!(result, AuthResult::Success)
}

async fn login(
    handle: &mut Handle<Client>,
    target: &Target,
    env: &Env,
    agent: Option<&dyn AgentSocket>,
    password: Option<&Secret>,
) -> Result<(), ConnectError> {
    let user = target.user.as_str();
    let rsa_hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
    let files = key_files(target, env);
    if let Some(agent) = agent
        && agent_login(handle, agent, user, &files, target.config.identities_only, rsa_hash).await
    {
        return Ok(());
    }
    // Keys with a passphrase are left to the agent, and named if the login fails; other keys that do not load are
    // passed over silently.
    let mut locked_keys = Vec::new();
    for file in &files {
        let key = match russh::keys::load_secret_key(file, None) {
            Ok(key) => key,
            Err(russh::keys::Error::KeyIsEncrypted) => {
                locked_keys.push(file.clone());
                continue;
            }
            Err(_) => continue,
        };
        let key = PrivateKeyWithHashAlg::new(Arc::new(key), rsa_hash);
        if handle.authenticate_publickey(user, key).await.is_ok_and(success) {
            return Ok(());
        }
    }
    let refused = |attempt| Err(ConnectProblem::NeedsPassword { attempt, locked_keys }.into());
    let Some(password) = password.map(Secret::expose) else { return refused(PasswordAttempt::NoneGiven) };
    if handle.authenticate_password(user, password).await.is_ok_and(success)
        || keyboard_interactive(handle, user, password).await?
    {
        return Ok(());
    }
    refused(PasswordAttempt::Refused)
}

/// The key files to try: those `~/.ssh/config` names, else the usual ones.
fn key_files(target: &Target, env: &Env) -> Vec<PathBuf> {
    if !target.config.identity_files.is_empty() {
        return target.config.identity_files.clone();
    }
    ["id_ed25519", "id_ecdsa", "id_rsa"].iter().map(|n| env.ssh_dir().join(n)).filter(|p| p.is_file()).collect()
}

async fn agent_login(
    handle: &mut Handle<Client>,
    agent: &dyn AgentSocket,
    user: &str,
    files: &[PathBuf],
    identities_only: bool,
    rsa_hash: Option<HashAlg>,
) -> bool {
    let Ok(pipe) = AgentPipe::open(agent) else { return false };
    let mut agent = AgentClient::connect(pipe);
    let Ok(identities) = agent.request_identities().await else { return false };
    // With IdentitiesOnly only the agent keys whose public half lies next to a named key file.
    let allowed: Vec<PublicKey> = files
        .iter()
        .filter_map(|f| std::fs::read_to_string(f.with_extension("pub")).ok())
        .filter_map(|text| PublicKey::from_openssh(text.trim()).ok())
        .collect();
    for identity in identities {
        let key = identity.public_key().into_owned();
        if identities_only && !allowed.iter().any(|a| a.key_data() == key.key_data()) {
            continue;
        }
        let hash = if key.algorithm().is_rsa() { rsa_hash } else { None };
        if handle.authenticate_publickey_with(user, key, hash, &mut agent).await.is_ok_and(success) {
            return true;
        }
    }
    false
}

/// Answers every prompt that hides its answer with the password, the others with nothing.
async fn keyboard_interactive(handle: &mut Handle<Client>, user: &str, password: &str) -> io::Result<bool> {
    let mut reply = handle.authenticate_keyboard_interactive_start(user, None).await.map_err(RemoteError::ssh)?;
    for _ in 0..4 {
        match reply {
            KeyboardInteractiveAuthResponse::Success => return Ok(true),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
            KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                let answers =
                    prompts.iter().map(|p| if p.echo { String::new() } else { password.to_owned() }).collect();
                reply = handle.authenticate_keyboard_interactive_respond(answers).await.map_err(RemoteError::ssh)?;
            }
        }
    }
    Ok(false)
}
