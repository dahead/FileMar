//! 26.1: stored secrets – the command `secret` stores a secret, reads it back, removes it and reads again, on a
//! thread of its own (the calls block), and writes the outcome to `secret-result.txt`: `ok`, `unsupported` (no
//! credential store in this session) or `error: <what failed>`.

use crate::form::Work;
use filemar_plugin_api::abi::FmStatus;
use filemar_plugin_api::{Host, wipe};

pub const RESULT_FILE: &str = "secret-result.txt";

const KEY: &str = "self-test";

pub fn run(host: &Host, work: &mut Work) {
    let host = *host;
    work.start(std::thread::spawn(move || {
        let outcome = match round_trip(&host) {
            Ok(()) => "ok".to_owned(),
            Err(e) if e.0 == FmStatus::UNSUPPORTED => "unsupported".to_owned(),
            Err(e) => format!("error: {e}"),
        };
        let _ = std::fs::write(host.storage_dir().join(RESULT_FILE), outcome);
    }));
}

fn round_trip(host: &Host) -> Result<(), filemar_plugin_api::Error> {
    host.secret_set(KEY, "first")?;
    host.secret_set(KEY, "s3cret ü")?;
    let mut read = host.secret_get(KEY)?.unwrap_or_default();
    let same = read == "s3cret ü";
    wipe(&mut read);
    host.secret_delete(KEY)?;
    let gone = host.secret_get(KEY)?.is_none();
    if same && gone { Ok(()) } else { Err(filemar_plugin_api::Error(FmStatus::FAILED)) }
}
