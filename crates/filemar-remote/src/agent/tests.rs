//! The agent pipe against a fake agent that answers slowly: russh's agent client gets every answer, and the runtime
//! keeps running other tasks while the agent takes its time.

use super::{AgentPipe, AgentSocket, AgentStream};
use russh::keys::agent::client::AgentClient;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

/// How long the fake agent takes for an answer.
const DELAY: Duration = Duration::from_millis(300);

/// An agent without keys: every request gets an empty identities answer, after `DELAY`.
struct SlowAgent {
    answer: Vec<u8>,
}

impl Read for SlowAgent {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        thread::sleep(DELAY);
        let n = self.answer.len().min(buf.len());
        buf[..n].copy_from_slice(&self.answer[..n]);
        self.answer.drain(..n);
        Ok(n)
    }
}

impl Write for SlowAgent {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // SSH_AGENT_IDENTITIES_ANSWER (12) with no keys.
        self.answer.extend_from_slice(&[0, 0, 0, 5, 12, 0, 0, 0, 0]);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct SlowSocket;

impl AgentSocket for SlowSocket {
    fn connect(&self) -> io::Result<Box<dyn AgentStream>> {
        Ok(Box::new(SlowAgent { answer: Vec::new() }))
    }
}

#[test]
fn the_runtime_runs_on_while_the_agent_answers() {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
    let ticks = Arc::new(AtomicUsize::new(0));
    let counted = ticks.clone();
    runtime.spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(10)).await;
            counted.fetch_add(1, Ordering::Relaxed);
        }
    });
    runtime.block_on(async {
        let mut agent = AgentClient::connect(AgentPipe::open(&SlowSocket).unwrap());
        for _ in 0..2 {
            assert!(agent.request_identities().await.unwrap().is_empty());
        }
    });
    // Two answers took at least 2 × DELAY; a pipe blocking the only runtime thread would leave the ticker at 0.
    assert!(ticks.load(Ordering::Relaxed) >= 10, "ticks: {}", ticks.load(Ordering::Relaxed));
}
