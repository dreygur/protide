//! Socket events reach the UI in batches, so a busy connection costs one
//! update and one frame per window rather than one per event.

use std::sync::mpsc;
use std::task::Poll;
use std::time::{Duration, Instant};

const BATCH_WINDOW: Duration = Duration::from_millis(4);
const BATCH_MAX: usize = 100;

/// Events that arrive within one batch window, at most `BATCH_MAX`.
fn collect_batch<T>(event_rx: &mpsc::Receiver<T>) -> Vec<T> {
    let deadline = Instant::now() + BATCH_WINDOW;
    let mut batch = Vec::new();
    while batch.len() < BATCH_MAX {
        let wait = deadline.saturating_duration_since(Instant::now());
        match event_rx.recv_timeout(wait) {
            Ok(event) => batch.push(event),
            Err(_) => break,
        }
    }
    batch
}

/// Sends the first event of a burst alone for latency, then the rest in
/// windows until one comes back empty.
fn forward_batches<T>(event_rx: mpsc::Receiver<T>, fwd_tx: async_channel::Sender<Vec<T>>) {
    while let Ok(first) = event_rx.recv() {
        if fwd_tx.try_send(vec![first]).is_err() {
            return;
        }
        loop {
            let batch = collect_batch(&event_rx);
            if batch.is_empty() {
                break;
            }
            if fwd_tx.try_send(batch).is_err() {
                return;
            }
        }
    }
}

/// Batches of the events on `event_rx`, gathered on a thread of their own.
pub(crate) fn spawn_batches<T: Send + 'static>(
    event_rx: mpsc::Receiver<T>,
) -> async_channel::Receiver<Vec<T>> {
    let (fwd_tx, fwd_rx) = async_channel::unbounded();
    std::thread::spawn(move || forward_batches(event_rx, fwd_tx));
    fwd_rx
}

/// Drops whatever follows the first event `closes`, and says whether there
/// was one.
pub(crate) fn cut_at_close<T>(batch: &mut Vec<T>, closes: impl Fn(&T) -> bool) -> bool {
    let close = batch.iter().position(closes);
    if let Some(ix) = close {
        batch.truncate(ix + 1);
    }
    close.is_some()
}

/// Lets queued work, such as a frame, run before the next batch.
pub(crate) async fn yield_now() {
    let mut yielded = false;
    std::future::poll_fn(|cx| {
        if yielded {
            return Poll::Ready(());
        }
        yielded = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await
}
