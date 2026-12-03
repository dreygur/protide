//! Cancelling a request in flight, shared by every protocol.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Notify;

/// What a cancelled request reports in place of its result.
pub const CANCELLED: &str = "Request cancelled";

/// Cancels one request from any thread. Clones share the same state.
#[derive(Clone, Default)]
pub struct CancelToken(Arc<State>);

#[derive(Default)]
struct State {
    cancelled: AtomicBool,
    notify: Notify,
}

impl CancelToken {
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.0.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::SeqCst)
    }

    async fn cancelled(&self) {
        // Registered before the check, so a cancel between the two still wakes it.
        let notified = self.0.notify.notified();
        if !self.is_cancelled() {
            notified.await;
        }
    }
}

/// Drive `work` on a runtime of its own until it finishes or `token` is
/// cancelled. Cancelling drops `work` and the runtime with it, which closes
/// every connection it opened, and returns `Err(CANCELLED)`.
/// Blocking: call it from a background thread.
pub fn run_cancellable<T>(
    token: &CancelToken,
    work: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Runtime error: {}", e))?;
    runtime.block_on(async {
        tokio::select! {
            biased;
            () = token.cancelled() => Err(CANCELLED.to_string()),
            result = work => result,
        }
    })
}
