//! The tokio runtime the SSH connections live on: two worker threads, started on first use. filemar's workers call
//! into it with [`block_on`]; they are never runtime threads themselves.

use std::future::Future;
use std::sync::LazyLock;
use tokio::runtime::Runtime;

// Made on first use; process-wide so all connections share one async runtime.
static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("filemar-ssh")
        .enable_io()
        .enable_time()
        .build()
        .expect("the SSH runtime starts")
});

/// Runs `future` to its end on the calling (non-runtime) thread.
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    RUNTIME.block_on(future)
}

/// Starts `future` on the runtime without waiting for it.
pub(crate) fn spawn<F: Future<Output = ()> + Send + 'static>(future: F) {
    RUNTIME.spawn(future);
}
